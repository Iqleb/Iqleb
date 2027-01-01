use super::super::chunk_extent::{header_at, WALK_STEPS};
use super::super::walked_extents;
use arrow::array::{ArrayRef, Int64Array, RecordBatch};
use parquet::arrow::arrow_reader::ParquetRecordBatchReaderBuilder;
use parquet::arrow::ArrowWriter;
use parquet::basic::Compression;
use parquet::file::metadata::ParquetMetaData;
use parquet::file::properties::WriterProperties;
use std::fs::File;
use std::sync::Arc;

fn seeded_parquet_chunk_family(rows: usize) -> (tempfile::TempDir, File) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("family.parquet");
    let mut state = 0x9E37_79B9_7F4A_7C15u64;
    let values: ArrayRef = Arc::new(Int64Array::from_iter_values((0..rows).map(|_| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state as i64
    })));
    let batch = RecordBatch::try_from_iter([("a", values)]).unwrap();
    let properties = WriterProperties::builder()
        .set_compression(Compression::UNCOMPRESSED)
        .set_dictionary_enabled(false)
        .set_data_page_row_count_limit(1)
        .set_write_batch_size(1)
        .build();
    let mut writer = ArrowWriter::try_new(
        File::create(&path).unwrap(),
        batch.schema(),
        Some(properties),
    )
    .unwrap();
    writer.write(&batch).unwrap();
    writer.close().unwrap();
    (dir, File::open(&path).unwrap())
}

fn steps_at(rows: usize) -> usize {
    let (_dir, mut file) = seeded_parquet_chunk_family(rows);
    let metadata = ParquetRecordBatchReaderBuilder::try_new(file.try_clone().unwrap())
        .unwrap()
        .metadata()
        .as_ref()
        .clone();
    WALK_STEPS.with(|steps| steps.set(0));
    walked_extents(&mut file, metadata).unwrap();
    WALK_STEPS.with(|steps| steps.get())
}

#[test]
fn parquet_chunk_walk_work_is_linear_at_n_and_8n() {
    let n = steps_at(2_000);
    let eight_n = steps_at(16_000);
    assert!(eight_n <= 8 * n + 4096, "steps(8N)={eight_n} steps(N)={n}");
}

fn steps_with_groups(groups: usize) -> usize {
    let (_dir, mut file) = seeded_parquet_chunk_family(200);
    let metadata = ParquetRecordBatchReaderBuilder::try_new(file.try_clone().unwrap())
        .unwrap()
        .metadata()
        .as_ref()
        .clone();
    let listed = vec![metadata.row_group(0).clone(); groups];
    let metadata = ParquetMetaData::new(metadata.file_metadata().clone(), listed);
    WALK_STEPS.with(|steps| steps.set(0));
    walked_extents(&mut file, metadata).unwrap();
    WALK_STEPS.with(|steps| steps.get())
}

#[test]
fn the_walk_is_bounded_by_the_file() {
    let (one, many) = (steps_with_groups(1), steps_with_groups(2000));
    let bound = 8 * one + (16 << 20) + 4096;
    assert!(2000 * one > bound, "{one}");
    assert!(many <= bound, "{one} then {many}");
}

#[test]
fn a_header_that_cannot_be_read_uses_the_allowance() {
    let mut file = tempfile::tempfile().unwrap();
    file.set_len(4096).unwrap();
    let mut allowance = 200;
    assert!(header_at(&mut file, 0, 4096, &mut allowance).is_none());
    assert!(allowance < 200);
    allowance = 0;
    WALK_STEPS.with(|steps| steps.set(0));
    assert!(header_at(&mut file, 0, 4096, &mut allowance).is_none());
    assert_eq!(WALK_STEPS.with(|steps| steps.get()), 0);
}
