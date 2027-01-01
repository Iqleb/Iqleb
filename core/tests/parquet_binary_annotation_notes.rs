use crate::common::parquet_footer::{parquet_bytes, refooted, Thrift};
use arrow::array::{Array, ArrayRef, BinaryArray, Int32Array, RecordBatch, StructArray};
use arrow::datatypes::{DataType, Field};
use iqleb_core::{convert, ConvertOptions, IqlebError, OutputFormat};
use std::path::Path;
use std::sync::Arc;

fn binary(bytes: &[&[u8]]) -> ArrayRef {
    Arc::new(BinaryArray::from_iter_values(bytes.iter().copied()))
}

fn annotated(batch: &RecordBatch, element: usize, logical: Thrift) -> Vec<u8> {
    let bytes = parquet_bytes(batch, None);
    refooted(&bytes, |footer| {
        footer.field(2).item(element).set(10, logical)
    })
}

fn variant_file() -> Vec<u8> {
    let fields = vec![
        Arc::new(Field::new("metadata", DataType::Binary, false)),
        Arc::new(Field::new("value", DataType::Binary, false)),
    ];
    let group = StructArray::new(
        fields.into(),
        vec![binary(&[b"\x01\x00\x00"]), binary(&[b"\x0c\x2a"])],
        None,
    );
    let batch = RecordBatch::try_from_iter(vec![
        ("id", Arc::new(Int32Array::from(vec![1])) as ArrayRef),
        ("var", Arc::new(group) as ArrayRef),
    ])
    .unwrap();
    annotated(
        &batch,
        2,
        Thrift::Struct(vec![(16, Thrift::Struct(vec![]))]),
    )
}

fn nested_variant_file() -> Vec<u8> {
    let inner = StructArray::new(
        vec![
            Arc::new(Field::new("metadata", DataType::Binary, false)),
            Arc::new(Field::new("value", DataType::Binary, false)),
        ]
        .into(),
        vec![binary(&[b"\x01\x00\x00"]), binary(&[b"\x0c\x2a"])],
        None,
    );
    let outer = StructArray::new(
        vec![Arc::new(Field::new(
            "inner",
            inner.data_type().clone(),
            false,
        ))]
        .into(),
        vec![Arc::new(inner) as ArrayRef],
        None,
    );
    let batch = RecordBatch::try_from_iter(vec![("outer", Arc::new(outer) as ArrayRef)]).unwrap();
    annotated(
        &batch,
        2,
        Thrift::Struct(vec![(16, Thrift::Struct(vec![]))]),
    )
}

fn geo_file(union_field: i16) -> Vec<u8> {
    let batch =
        RecordBatch::try_from_iter(vec![("geom", binary(&[b"\x01\x01\x00\x00\x00"]))]).unwrap();
    annotated(
        &batch,
        1,
        Thrift::Struct(vec![(union_field, Thrift::Struct(vec![]))]),
    )
}

fn notes_of(bytes: &[u8], dir: &Path, fail_on_loss: bool) -> Result<Vec<String>, IqlebError> {
    let input = crate::common::write_file(dir, "in.parquet", bytes);
    let options = ConvertOptions {
        to: OutputFormat::Csv,
        fail_on_loss,
        ..Default::default()
    };
    convert(&input, &dir.join("out.csv"), &options, |_| {}).map(|report| report.notes)
}

#[test]
fn a_variant_column_is_noted_as_its_stored_bytes() {
    let dir = tempfile::tempdir().unwrap();
    let notes = notes_of(&variant_file(), dir.path(), false).unwrap();
    assert_eq!(
        notes,
        ["Lost detail in columns: var VARIANT -> struct of stored bytes (Variant encoding, not decoded)"]
    );
}

#[test]
fn geometry_and_geography_columns_are_noted_as_wkb_bytes() {
    let dir = tempfile::tempdir().unwrap();
    for (field, change) in [
        (17, "GEOMETRY -> binary (WKB bytes; CRS dropped)"),
        (
            18,
            "GEOGRAPHY -> binary (WKB bytes; CRS and algorithm dropped)",
        ),
    ] {
        let notes = notes_of(&geo_file(field), dir.path(), false).unwrap();
        assert_eq!(notes, [format!("Lost detail in columns: geom {change}")]);
    }
}

#[test]
fn fail_on_loss_refuses_the_dropped_annotations() {
    let dir = tempfile::tempdir().unwrap();
    for bytes in [variant_file(), geo_file(17), geo_file(18)] {
        let error = notes_of(&bytes, dir.path(), true).unwrap_err();
        assert!(
            matches!(&error, IqlebError::FidelityLoss { kinds, .. } if kinds == "valueDetailLost"),
            "{error}"
        );
    }
}

#[test]
fn a_variant_nested_in_a_struct_is_noted_under_its_top_level_column() {
    let dir = tempfile::tempdir().unwrap();
    let notes = notes_of(&nested_variant_file(), dir.path(), false).unwrap();
    assert_eq!(
        notes,
        ["Lost detail in columns: outer VARIANT -> struct of stored bytes (Variant encoding, not decoded)"]
    );
}

#[test]
fn a_file_without_these_annotations_adds_no_note() {
    let dir = tempfile::tempdir().unwrap();
    let batch = RecordBatch::try_from_iter(vec![(
        "id",
        Arc::new(Int32Array::from(vec![1])) as ArrayRef,
    )])
    .unwrap();
    let bytes = parquet_bytes(&batch, None);
    assert!(notes_of(&bytes, dir.path(), false).unwrap().is_empty());
}
