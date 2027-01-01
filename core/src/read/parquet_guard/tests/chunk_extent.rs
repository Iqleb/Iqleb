use super::super::walked_extents;
use arrow::array::{ArrayRef, Int32Array, RecordBatch};
use parquet::arrow::arrow_reader::ParquetRecordBatchReaderBuilder;
use parquet::arrow::ArrowWriter;
use parquet::basic::Compression;
use parquet::file::metadata::{ColumnChunkMetaDataBuilder, ParquetMetaData, ParquetMetaDataWriter};
use parquet::file::properties::WriterProperties;
use std::fs::File;
use std::sync::Arc;

const PAGES: i64 = 3;

fn three_pages() -> (tempfile::TempDir, File, ParquetMetaData) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("t.parquet");
    let values: ArrayRef = Arc::new(Int32Array::from_iter_values(1..=10));
    let batch = RecordBatch::try_from_iter([("a", values)]).unwrap();
    let properties = WriterProperties::builder()
        .set_compression(Compression::UNCOMPRESSED)
        .set_dictionary_enabled(false)
        .set_data_page_row_count_limit(4)
        .set_write_batch_size(4)
        .build();
    let mut writer = ArrowWriter::try_new(
        File::create(&path).unwrap(),
        batch.schema(),
        Some(properties),
    )
    .unwrap();
    writer.write(&batch).unwrap();
    writer.close().unwrap();
    let metadata = ParquetRecordBatchReaderBuilder::try_new(File::open(&path).unwrap())
        .unwrap()
        .metadata()
        .as_ref()
        .clone();
    let column = metadata.row_group(0).column(0);
    let pages_end = (column.data_page_offset() + column.compressed_size()) as usize;
    let mut bytes = std::fs::read(&path).unwrap()[..pages_end].to_vec();
    ParquetMetaDataWriter::new(&mut bytes, &metadata)
        .finish()
        .unwrap();
    std::fs::write(&path, bytes).unwrap();
    (dir, File::open(&path).unwrap(), metadata)
}

fn edited(
    metadata: &ParquetMetaData,
    edit: impl FnOnce(ColumnChunkMetaDataBuilder) -> ColumnChunkMetaDataBuilder,
) -> ParquetMetaData {
    let group = metadata.row_group(0);
    let column = edit(group.column(0).clone().into_builder())
        .build()
        .unwrap();
    let group = group
        .clone()
        .into_builder()
        .set_column_metadata(vec![column])
        .build()
        .unwrap();
    ParquetMetaData::new(metadata.file_metadata().clone(), vec![group])
}

fn size_after_walk(file: &mut File, metadata: ParquetMetaData) -> i64 {
    walked_extents(file, metadata)
        .unwrap()
        .row_group(0)
        .column(0)
        .compressed_size()
}

#[test]
fn a_size_short_by_bytes_of_the_last_page_is_restored() {
    let (_dir, mut file, metadata) = three_pages();
    let exact = metadata.row_group(0).column(0).compressed_size();
    let short = edited(&metadata, |c| c.set_total_compressed_size(exact - 5));
    assert_eq!(size_after_walk(&mut file, short), exact);
}

#[test]
fn a_size_short_by_a_whole_page_is_not_restored() {
    let (_dir, mut file, metadata) = three_pages();
    let exact = metadata.row_group(0).column(0).compressed_size();
    let page = exact / PAGES;
    let short = edited(&metadata, |c| c.set_total_compressed_size(exact - page));
    assert_eq!(size_after_walk(&mut file, short), exact - page);
}

#[test]
fn a_size_past_the_footer_is_cut_back_to_the_pages() {
    let (_dir, mut file, metadata) = three_pages();
    let exact = metadata.row_group(0).column(0).compressed_size();
    let long = edited(&metadata, |c| c.set_total_compressed_size(exact + 500));
    assert_eq!(size_after_walk(&mut file, long), exact);
}

#[test]
fn a_page_after_the_declared_values_keeps_the_stated_size() {
    let (_dir, mut file, metadata) = three_pages();
    let exact = metadata.row_group(0).column(0).compressed_size();
    let fewer = edited(&metadata, |c| c.set_num_values(8));
    assert_eq!(size_after_walk(&mut file, fewer), exact);
}

#[test]
fn more_declared_values_than_the_pages_hold_keep_the_stated_size() {
    let (_dir, mut file, metadata) = three_pages();
    let exact = metadata.row_group(0).column(0).compressed_size();
    let more = edited(&metadata, |c| {
        c.set_num_values(11).set_total_compressed_size(exact - 5)
    });
    assert_eq!(size_after_walk(&mut file, more), exact - 5);
}

#[test]
fn a_size_of_zero_stays_zero() {
    let (_dir, mut file, metadata) = three_pages();
    let zero = edited(&metadata, |c| c.set_total_compressed_size(0));
    assert_eq!(size_after_walk(&mut file, zero), 0);
}

#[test]
fn an_exact_size_is_left_alone() {
    let (_dir, mut file, metadata) = three_pages();
    let exact = metadata.row_group(0).column(0).compressed_size();
    assert_eq!(size_after_walk(&mut file, metadata), exact);
}

#[test]
fn a_negative_offset_or_size_is_left_alone_without_a_panic() {
    let (_dir, mut file, metadata) = three_pages();
    let exact = metadata.row_group(0).column(0).compressed_size();
    let behind = edited(&metadata, |c| c.set_data_page_offset(-4));
    assert_eq!(size_after_walk(&mut file, behind), exact);
    let negative = edited(&metadata, |c| c.set_total_compressed_size(-1));
    assert_eq!(size_after_walk(&mut file, negative), -1);
}

#[test]
fn a_chunk_declaring_no_values_with_no_page_at_its_start_is_left_alone() {
    let (_dir, mut file, metadata) = three_pages();
    let exact = metadata.row_group(0).column(0).compressed_size();
    let at_footer = metadata.row_group(0).column(0).data_page_offset() + exact;
    let none = edited(&metadata, |c| {
        c.set_num_values(0).set_data_page_offset(at_footer)
    });
    assert_eq!(size_after_walk(&mut file, none), exact);
}
