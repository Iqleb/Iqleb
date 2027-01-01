use crate::common;
use crate::common::ipc_file::ipc_file;

use arrow::array::{
    ArrayRef, BinaryArray, Decimal128Array, DictionaryArray, LargeStringArray, RecordBatch,
    TimestampMillisecondArray, UInt64Array,
};
use arrow::datatypes::Int32Type;
use common::{convert_to, inspect, write_file};
use iqleb_core::{Inspection, OutputFormat};
use std::sync::Arc;

fn arrow_types(info: &Inspection) -> Vec<(&str, &str)> {
    info.columns
        .iter()
        .map(|column| (column.name.as_str(), column.arrow_type.as_str()))
        .collect()
}

#[test]
fn a_csv_reports_the_arrow_type_inferred_from_its_sample() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "typed.csv",
        "id,name,score,flag,day,at\n\
         1,Amina,87.5,true,2024-01-02,2024-01-02T03:04:05Z\n\
         2,Omar,63.25,false,2024-02-03,2024-02-03T04:05:06Z\n",
    );

    assert_eq!(
        arrow_types(&inspect(&input)),
        [
            ("id", "Int64"),
            ("name", "Utf8"),
            ("score", "Float64"),
            ("flag", "Boolean"),
            ("day", "Date32"),
            ("at", "Timestamp(µs)"),
        ]
    );
}

#[test]
fn nested_json_reports_list_and_struct_types() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "nested.json",
        r#"[{"id": 1, "tags": ["a", "b"], "meta": {"k": 1}}]"#,
    );

    assert_eq!(
        arrow_types(&inspect(&input)),
        [
            ("id", "Int64"),
            ("tags", "List(Utf8)"),
            ("meta", "Struct(\"k\": Int64)"),
        ]
    );
}

#[test]
fn a_parquet_reports_the_types_its_schema_declares() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "source.csv", "id,name\n1,Amina\n2,Omar\n");
    let parquet = convert_to(&input, OutputFormat::Parquet);

    assert_eq!(
        arrow_types(&inspect(&parquet)),
        [("id", "Int64"), ("name", "Utf8")]
    );
}

#[test]
fn an_arrow_file_reports_the_types_iqleb_reads_it_as() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("typed.arrow");
    let columns: Vec<(&str, ArrayRef)> = vec![
        ("count", Arc::new(UInt64Array::from(vec![u64::MAX]))),
        (
            "at",
            Arc::new(TimestampMillisecondArray::from(vec![0]).with_timezone("UTC")),
        ),
        (
            "price",
            Arc::new(
                Decimal128Array::from(vec![1234])
                    .with_precision_and_scale(10, 2)
                    .unwrap(),
            ),
        ),
        ("blob", Arc::new(BinaryArray::from(vec![&b"\x00\xff"[..]]))),
        ("note", Arc::new(LargeStringArray::from(vec!["long"]))),
        (
            "tier",
            Arc::new(DictionaryArray::<Int32Type>::from_iter(["gold"])),
        ),
    ];
    let batch = RecordBatch::try_from_iter(columns).unwrap();
    std::fs::write(&path, ipc_file(&batch)).unwrap();

    assert_eq!(
        arrow_types(&inspect(&path)),
        [
            ("count", "UInt64"),
            ("at", "Timestamp(µs)"),
            ("price", "Utf8"),
            ("blob", "Binary"),
            ("note", "Utf8"),
            ("tier", "Utf8"),
        ]
    );
}

#[test]
fn inspect_json_carries_the_arrow_type_next_to_the_ui_type() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "data.csv", "id,name\n1,Amina\n");
    let json = serde_json::to_value(inspect(&input)).unwrap();

    assert_eq!(json["columns"][0]["type"], "integer");
    assert_eq!(json["columns"][0]["arrowType"], "Int64");
    assert_eq!(json["columns"][1]["arrowType"], "Utf8");
}
