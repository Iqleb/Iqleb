use super::super::pages::check_page_headers;
use super::support::{metadata_of, CountingReader};
use arrow::array::{ArrayRef, Int64Array, RecordBatch};
use parquet::arrow::ArrowWriter;
use parquet::file::metadata::{ParquetMetaData, ParquetMetaDataBuilder, RowGroupMetaData};
use parquet::file::properties::WriterProperties;
use std::io::Cursor;
use std::path::Path;
use std::sync::Arc;

fn many_pages() -> Vec<u8> {
    let values = Int64Array::from_iter_values(0..20_000);
    let batch = RecordBatch::try_from_iter([("a", Arc::new(values) as ArrayRef)]).unwrap();
    let properties = WriterProperties::builder()
        .set_dictionary_enabled(false)
        .set_data_page_size_limit(64)
        .set_write_batch_size(3)
        .build();
    let mut bytes = Vec::new();
    let mut writer = ArrowWriter::try_new(&mut bytes, batch.schema(), Some(properties)).unwrap();
    writer.write(&batch).unwrap();
    writer.close().unwrap();
    bytes
}

fn with_row_groups_sharing_the_first_chunk(
    metadata: &ParquetMetaData,
    groups: usize,
) -> ParquetMetaData {
    let group = metadata.row_group(0);
    let repeated = (0..groups)
        .map(|_| {
            RowGroupMetaData::builder(group.schema_descr_ptr())
                .set_num_rows(group.num_rows())
                .set_column_metadata(group.columns().to_vec())
                .build()
                .unwrap()
        })
        .collect();
    ParquetMetaDataBuilder::new(metadata.file_metadata().clone())
        .set_row_groups(repeated)
        .build()
}

fn walk(bytes: &[u8], metadata: &ParquetMetaData) -> (Result<(), String>, u64) {
    let mut reader = CountingReader {
        inner: Cursor::new(bytes.to_vec()),
        bytes: 0,
    };
    let verdict = check_page_headers(Path::new("t.parquet"), &mut reader, metadata)
        .map(|_| ())
        .map_err(|error| error.to_string());
    (verdict, reader.bytes)
}

#[test]
fn chunks_that_cover_the_same_bytes_are_refused_before_their_pages_are_walked() {
    let bytes = many_pages();
    let metadata = metadata_of(&bytes);
    let (small, small_bytes) = walk(
        &bytes,
        &with_row_groups_sharing_the_first_chunk(&metadata, 4),
    );
    let (large, large_bytes) = walk(
        &bytes,
        &with_row_groups_sharing_the_first_chunk(&metadata, 32),
    );
    assert!(
        small.unwrap_err().contains("the footer is damaged"),
        "four chunks over one range"
    );
    assert!(
        large.unwrap_err().contains("the footer is damaged"),
        "thirty-two chunks over one range"
    );
    assert!(
        large_bytes <= small_bytes,
        "{small_bytes} bytes at N, {large_bytes} at 8N"
    );
}

#[test]
fn a_single_chunk_is_walked_once() {
    let bytes = many_pages();
    let metadata = metadata_of(&bytes);
    assert_eq!(walk(&bytes, &metadata).0, Ok(()));
}
