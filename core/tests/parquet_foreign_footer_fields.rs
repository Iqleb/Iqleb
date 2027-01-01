use crate::common::parquet_footer::{csv_of, parquet_bytes, refooted, refusal_of, Thrift};
use arrow::array::{Int32Array, RecordBatch};
use parquet::basic::Compression;
use parquet::file::properties::WriterProperties;
use std::sync::Arc;

fn plain_bytes() -> Vec<u8> {
    let column = Int32Array::from_iter_values((0..39).map(|i| 1552 + i % 3));
    let batch = RecordBatch::try_from_iter(vec![("l_partkey", Arc::new(column) as _)]).unwrap();
    let properties = WriterProperties::builder()
        .set_compression(Compression::SNAPPY)
        .set_dictionary_enabled(false)
        .build();
    parquet_bytes(&batch, Some(properties))
}

fn with_column_field(bytes: &[u8], id: i16, value: Thrift) -> Vec<u8> {
    refooted(bytes, |footer| {
        let group = footer.field(4).item(0);
        group.field(1).item(0).field(3).set(id, value);
    })
}

fn dremio_list() -> Thrift {
    Thrift::List(
        12,
        vec![Thrift::Struct(vec![
            (
                1,
                Thrift::Struct(vec![(1, Thrift::I64(0)), (2, Thrift::I64(162))]),
            ),
            (2, Thrift::I64(22)),
        ])],
    )
}

#[test]
fn a_list_in_the_bloom_filter_length_field_is_ignored_like_other_readers_do() {
    let expected = csv_of(&plain_bytes()).unwrap();
    let bytes = with_column_field(&plain_bytes(), 15, dremio_list());
    assert_eq!(csv_of(&bytes).unwrap(), expected);
}

#[test]
fn other_wire_types_in_the_bloom_filter_length_field_are_still_refused() {
    let text = Thrift::Binary(b"x".to_vec());
    let bytes = with_column_field(&plain_bytes(), 15, text);
    assert!(refusal_of(&bytes).ends_with("expected Parquet: the footer is damaged"));
}

#[test]
fn the_strict_walk_used_by_the_fuzz_oracle_still_rejects_the_foreign_list() {
    let accepted = with_column_field(&plain_bytes(), 15, dremio_list());
    assert!(!iqleb_core::walk_diff::walk_accepts_bytes(&accepted));
    assert!(iqleb_core::walk_diff::walk_accepts_bytes(&plain_bytes()));
}
