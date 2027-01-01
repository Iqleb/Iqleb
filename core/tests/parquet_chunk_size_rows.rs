use crate::common;
use crate::common::parquet_footer::{csv_of, decoded, parquet_bytes, refooted, refusal_of, Thrift};

use arrow::array::{ArrayRef, Int32Array, RecordBatch};
use parquet::basic::Compression;
use parquet::file::properties::WriterProperties;
use std::sync::Arc;

const PAGE_DAMAGED: &str = "expected Parquet: a data page is damaged";
const DAMAGED: &str = "expected Parquet: the footer is damaged";

fn written(rows: i32, properties: WriterProperties) -> Vec<u8> {
    let column: ArrayRef = Arc::new(Int32Array::from_iter_values(1..=rows));
    let batch = RecordBatch::try_from_iter([("a", column)]).unwrap();
    parquet_bytes(&batch, Some(properties))
}

fn plain() -> WriterProperties {
    WriterProperties::builder()
        .set_compression(Compression::UNCOMPRESSED)
        .set_dictionary_enabled(false)
        .build()
}

fn ten_rows_in_two_pages() -> Vec<u8> {
    let properties = plain()
        .into_builder()
        .set_data_page_row_count_limit(5)
        .set_write_batch_size(5)
        .build();
    written(10, properties)
}

fn with_chunk_size(bytes: &[u8], size: i64) -> Vec<u8> {
    refooted(bytes, |tree| {
        let chunk = tree.field(4).item(0).field(1).item(0);
        chunk.field(3).set(7, Thrift::I64(size));
    })
}

fn first_page_len(bytes: &[u8]) -> i64 {
    let (mut header, header_len) = decoded(&bytes[4..]);
    (header_len as i64) + header.field(3).int()
}

#[test]
fn a_chunk_stating_size_zero_is_refused_not_read_as_empty() {
    let bytes = written(5, plain());
    assert_eq!(csv_of(&bytes).unwrap(), "a\n1\n2\n3\n4\n5\n");
    let patched = with_chunk_size(&bytes, 0);
    assert!(refusal_of(&patched).ends_with(PAGE_DAMAGED));
    let dir = tempfile::tempdir().unwrap();
    let path = common::write_file(dir.path(), "zero.parquet", &patched);
    let error = iqleb_core::inspect(&path, None).unwrap_err();
    assert!(error.to_string().ends_with(PAGE_DAMAGED), "{error}");
}

#[test]
fn a_chunk_size_covering_fewer_pages_than_the_footer_rows_is_refused() {
    let bytes = ten_rows_in_two_pages();
    assert_eq!(csv_of(&bytes).unwrap().lines().count(), 11);
    let patched = with_chunk_size(&bytes, first_page_len(&bytes));
    assert!(refusal_of(&patched).ends_with(DAMAGED));
    let dir = tempfile::tempdir().unwrap();
    let path = common::write_file(dir.path(), "short.parquet", &patched);
    let error = iqleb_core::inspect(&path, None).unwrap_err();
    assert!(error.to_string().ends_with(DAMAGED), "{error}");
}

#[test]
fn pages_holding_more_rows_than_the_footer_declares_are_refused() {
    let bytes = ten_rows_in_two_pages();
    let patched = refooted(&bytes, |tree| {
        tree.set(3, Thrift::I64(5));
        let group = tree.field(4).item(0);
        group.set(3, Thrift::I64(5));
        group.field(1).item(0).field(3).set(5, Thrift::I64(5));
    });
    assert!(refusal_of(&patched).ends_with(DAMAGED));
}
