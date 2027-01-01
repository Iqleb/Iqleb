use crate::common;
use crate::common::parquet_footer::{csv_of, parquet_bytes, refooted, refusal_of, Thrift};
use arrow::array::{FixedSizeBinaryArray, Int32Array, RecordBatch};
use parquet::basic::Compression;
use parquet::file::properties::WriterProperties;
use std::sync::Arc;

fn written(batch: &RecordBatch) -> Vec<u8> {
    let properties = WriterProperties::builder()
        .set_compression(Compression::UNCOMPRESSED)
        .set_dictionary_enabled(false)
        .build();
    parquet_bytes(batch, Some(properties))
}

fn int32_bytes() -> Vec<u8> {
    let column = Int32Array::from_iter_values(0..10);
    written(&RecordBatch::try_from_iter(vec![("int32_uuid", Arc::new(column) as _)]).unwrap())
}

fn eight_byte_bytes() -> Vec<u8> {
    let column = FixedSizeBinaryArray::try_from_iter(
        (0..10u8).map(|i| [i; 8]).collect::<Vec<_>>().into_iter(),
    )
    .unwrap();
    written(&RecordBatch::try_from_iter(vec![("id", Arc::new(column) as _)]).unwrap())
}

fn uuid() -> Thrift {
    Thrift::Struct(vec![(14, Thrift::Struct(vec![]))])
}

fn annotated(bytes: &[u8], length: i32, logical: Thrift) -> Vec<u8> {
    refooted(bytes, |footer| {
        let column = footer.field(2).item(1);
        column.set(2, Thrift::I32(length));
        column.set(10, logical);
    })
}

#[test]
fn a_uuid_annotation_on_an_int32_column_is_ignored() {
    let bytes = int32_bytes();
    let expected = csv_of(&bytes).unwrap();
    assert_eq!(csv_of(&annotated(&bytes, 16, uuid())).unwrap(), expected);
}

#[test]
fn a_uuid_annotation_on_a_fixed_column_of_the_wrong_width_is_ignored() {
    let bytes = eight_byte_bytes();
    let expected = csv_of(&bytes).unwrap();
    assert_eq!(csv_of(&annotated(&bytes, 8, uuid())).unwrap(), expected);
}

#[test]
fn an_annotation_that_is_not_a_logical_type_union_is_still_a_damaged_footer() {
    let bytes = annotated(&int32_bytes(), 16, Thrift::I32(14));
    assert!(refusal_of(&bytes).ends_with("expected Parquet: the footer is damaged"));
}

#[test]
fn an_annotation_followed_by_another_schema_field_is_left_alone() {
    let bytes = refooted(&int32_bytes(), |footer| {
        let column = footer.field(2).item(1);
        column.set(2, Thrift::I32(16));
        column.set(10, uuid());
        column.set(11, Thrift::I32(0));
    });
    assert!(refusal_of(&bytes).ends_with("expected Parquet: the footer is damaged"));
}

#[test]
fn a_real_uuid_column_keeps_its_annotation_when_another_quirk_is_repaired() {
    let column = FixedSizeBinaryArray::try_from_iter(
        (0..10u8).map(|i| [i; 16]).collect::<Vec<_>>().into_iter(),
    )
    .unwrap();
    let batch = RecordBatch::try_from_iter(vec![("id", Arc::new(column) as _)]).unwrap();
    let valid = annotated(&written(&batch), 16, uuid());
    let repaired = refooted(&valid, |footer| {
        let meta = footer.field(4).item(0).field(1).item(0).field(3);
        meta.set(
            15,
            Thrift::List(12, vec![Thrift::Struct(vec![(1, Thrift::I64(0))])]),
        );
    });
    let dir = tempfile::tempdir().unwrap();
    let schema_of = |name: &str, bytes: &[u8]| {
        let path = common::write_file(dir.path(), name, bytes);
        common::schema_of(&iqleb_core::inspect(&path, None).unwrap())
    };
    assert_eq!(
        schema_of("valid.parquet", &valid),
        schema_of("repaired.parquet", &repaired)
    );
    assert_eq!(csv_of(&repaired).unwrap(), csv_of(&valid).unwrap());
}
