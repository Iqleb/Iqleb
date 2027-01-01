use crate::common;
use crate::common::parquet_footer::{csv_of, parquet_bytes, refooted, refusal_of, Thrift};

use arrow::array::{ArrayRef, Int32Array, RecordBatch};
use parquet::basic::Compression;
use parquet::file::properties::WriterProperties;
use std::sync::Arc;

const REPEATED_VALUES: [u8; 171] = [
    0x50, 0x41, 0x52, 0x31, 0x15, 0x04, 0x15, 0x16, 0x15, 0x16, 0x4c, 0x15, 0x02, 0x15, 0x04, 0x00,
    0x00, 0x07, 0x00, 0x00, 0x00, 0x70, 0x61, 0x72, 0x71, 0x75, 0x65, 0x74, 0x15, 0x00, 0x15, 0x10,
    0x15, 0x10, 0x2c, 0x15, 0x06, 0x15, 0x04, 0x15, 0x06, 0x15, 0x08, 0x00, 0x00, 0x02, 0x00, 0x00,
    0x00, 0x03, 0x07, 0x00, 0x03, 0x15, 0x02, 0x19, 0x2c, 0x48, 0x0b, 0x68, 0x69, 0x76, 0x65, 0x5f,
    0x73, 0x63, 0x68, 0x65, 0x6d, 0x61, 0x15, 0x02, 0x00, 0x15, 0x0c, 0x25, 0x02, 0x18, 0x01, 0x78,
    0x00, 0x16, 0x06, 0x19, 0x1c, 0x19, 0x1c, 0x26, 0x08, 0x1c, 0x15, 0x0c, 0x19, 0x35, 0x06, 0x04,
    0x08, 0x19, 0x18, 0x01, 0x78, 0x15, 0x00, 0x16, 0x06, 0x16, 0x48, 0x16, 0x48, 0x26, 0x08, 0x00,
    0x00, 0x16, 0x48, 0x16, 0x06, 0x00, 0x28, 0x2a, 0x70, 0x61, 0x72, 0x71, 0x75, 0x65, 0x74, 0x2d,
    0x6d, 0x72, 0x20, 0x76, 0x65, 0x72, 0x73, 0x69, 0x6f, 0x6e, 0x20, 0x31, 0x2e, 0x32, 0x2e, 0x35,
    0x2d, 0x63, 0x64, 0x68, 0x34, 0x2e, 0x35, 0x2e, 0x30, 0x20, 0x28, 0x62, 0x75, 0x69, 0x6c, 0x64,
    0x20, 0x29, 0x00, 0x6e, 0x00, 0x00, 0x00, 0x50, 0x41, 0x52, 0x31,
];

const PARQUET_ROWS: &str = "x\nbase64:cGFycXVldA==\nbase64:cGFycXVldA==\nbase64:cGFycXVldA==\n";
const SHORT_BY_HEADER: i64 = 13;

fn with_chunk_size(bytes: &[u8], edit: impl FnOnce(i64) -> i64) -> Vec<u8> {
    refooted(bytes, |tree| {
        let meta = tree.field(4).item(0).field(1).item(0).field(3);
        let size = meta.field(7).int();
        meta.set(7, Thrift::I64(edit(size)));
    })
}

fn with_chunk_values(bytes: &[u8], values: i64) -> Vec<u8> {
    refooted(bytes, |tree| {
        let meta = tree.field(4).item(0).field(1).item(0).field(3);
        meta.set(5, Thrift::I64(values));
    })
}

fn paged_numbers(rows: i32) -> Vec<u8> {
    let column: ArrayRef = Arc::new(Int32Array::from_iter_values(1..=rows));
    let batch = RecordBatch::try_from_iter([("a", column)]).unwrap();
    let properties = WriterProperties::builder()
        .set_compression(Compression::UNCOMPRESSED)
        .set_dictionary_enabled(false)
        .set_data_page_row_count_limit(4)
        .set_write_batch_size(4)
        .build();
    parquet_bytes(&batch, Some(properties))
}

fn numbers_csv(rows: i32) -> String {
    (1..=rows).fold(String::from("a\n"), |text, n| format!("{text}{n}\n"))
}

#[test]
fn a_chunk_size_short_by_the_data_page_header_converts() {
    assert_eq!(csv_of(&REPEATED_VALUES).unwrap(), PARQUET_ROWS);
}

#[test]
fn the_same_file_with_the_header_counted_converts() {
    let exact = with_chunk_size(&REPEATED_VALUES, |size| size + SHORT_BY_HEADER);
    assert_eq!(csv_of(&exact).unwrap(), PARQUET_ROWS);
}

#[test]
fn a_chunk_size_long_by_trailing_bytes_converts() {
    let long = with_chunk_size(&REPEATED_VALUES, |size| size + SHORT_BY_HEADER + 23);
    assert_eq!(csv_of(&long).unwrap(), PARQUET_ROWS);
}

#[test]
fn a_chunk_size_ending_past_the_footer_converts() {
    let past = with_chunk_size(&REPEATED_VALUES, |size| size + 409);
    assert_eq!(csv_of(&past).unwrap(), PARQUET_ROWS);
}

#[test]
fn a_multi_page_chunk_size_short_by_a_header_converts() {
    let bytes = paged_numbers(10);
    assert_eq!(csv_of(&bytes).unwrap(), numbers_csv(10));
    let short = with_chunk_size(&bytes, |size| size - 5);
    assert_eq!(csv_of(&short).unwrap(), numbers_csv(10));
}

#[test]
fn a_multi_page_chunk_size_long_by_trailing_bytes_converts() {
    let bytes = paged_numbers(10);
    let long = with_chunk_size(&bytes, |size| size + 7);
    assert_eq!(csv_of(&long).unwrap(), numbers_csv(10));
}

#[test]
fn a_chunk_declaring_more_values_than_its_pages_hold_is_refused() {
    let declared = with_chunk_values(&REPEATED_VALUES, 4);
    assert!(refusal_of(&declared).contains("Parquet"));
    let exact = with_chunk_size(&declared, |size| size + SHORT_BY_HEADER);
    assert!(refusal_of(&exact).contains("Parquet"));
}

#[test]
fn a_chunk_size_past_the_end_of_the_file_with_too_few_values_is_refused() {
    let bytes = paged_numbers(10);
    let truncated = with_chunk_values(&with_chunk_size(&bytes, |size| size + 5_000), 40);
    assert!(refusal_of(&truncated).contains("Parquet"));
}

#[test]
fn inspect_counts_the_rows_of_a_chunk_size_short_by_the_data_page_header() {
    let dir = tempfile::tempdir().unwrap();
    let path = common::write_file(dir.path(), "r.parquet", REPEATED_VALUES);
    assert_eq!(common::inspect(&path).row_count, Some(3));
}
