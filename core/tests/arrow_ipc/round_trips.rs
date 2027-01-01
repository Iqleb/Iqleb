use super::support::*;
use crate::common;
use crate::common::ipc_file::ipc_file;
use arrow::array::{
    DictionaryArray, Float32Array, Int32Array, Int64Array, LargeStringArray, RecordBatch,
    StringArray,
};
use arrow::datatypes::{DataType, Field, Int32Type, Schema};
use common::{convert_to, inspect, write_file};
use iqleb_core::{convert, ConvertOptions, IqlebError, OutputFormat};
use std::sync::Arc;

fn csv_table(columns: usize, rows: usize, cell: impl Fn(usize, usize) -> String) -> String {
    let line = |values: Vec<String>| values.join(",") + "\n";
    let header = line((0..columns).map(|column| format!("c{column}")).collect());
    (0..rows).fold(header, |table, row| {
        table + &line((0..columns).map(|column| cell(row, column)).collect())
    })
}

#[test]
fn wide_arrow_output_converts_back_to_csv_and_parquet() {
    let dir = tempfile::tempdir().unwrap();
    let number = |row, column| integer(row, column).to_string();
    let text = |row, column| format!("v{:09}", row * 31 + column);
    for (name, table) in [
        ("int32", csv_table(32, 20_000, number)),
        ("int40", csv_table(40, 20_000, number)),
        ("int100", csv_table(100, 20_000, number)),
        ("text20", csv_table(20, 20_000, text)),
    ] {
        let csv = write_file(dir.path(), &format!("{name}.csv"), &table);
        let arrow = convert_to(&csv, OutputFormat::Arrow);
        let round_trip = std::fs::read_to_string(convert_to(&arrow, OutputFormat::Csv)).unwrap();
        assert!(round_trip == table, "{name} changed on its way back to CSV");
        assert_eq!(
            parquet_rows(&convert_to(&arrow, OutputFormat::Parquet)),
            20_000,
            "{name}"
        );
    }
}

#[test]
fn an_uncompressed_arrow_file_holding_one_large_batch_converts() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ipc_default.arrow");
    let batch = RecordBatch::try_from_iter((0..20).map(|column| {
        let values = Int64Array::from_iter_values((0..100_000).map(|row| integer(row, column)));
        (
            format!("c{column}"),
            Arc::new(values) as arrow::array::ArrayRef,
        )
    }))
    .unwrap();
    std::fs::write(&path, ipc_file(&batch)).unwrap();

    let csv = std::fs::read_to_string(convert_to(&path, OutputFormat::Csv)).unwrap();
    assert!(csv == csv_table(20, 100_000, |row, column| integer(row, column).to_string()));
    assert_eq!(
        parquet_rows(&convert_to(&path, OutputFormat::Parquet)),
        100_000
    );
}

#[test]
fn csv_round_trips_the_six_scalar_types_through_arrow() {
    let dir = tempfile::tempdir().unwrap();
    let csv = write_file(
        dir.path(),
        "people.csv",
        "id,price,name,active,joined,seen\n\
         1,19.99,Amina,true,2024-01-15,2024-01-15T10:30:00\n\
         2,,Omar,false,2023-06-01,2023-06-01T00:00:01\n",
    );

    let arrow = convert_to(&csv, OutputFormat::Arrow);
    let schema = arrow_schema(&arrow);
    assert_eq!(schema.field(0).data_type(), &DataType::Int64);
    assert_eq!(schema.field(1).data_type(), &DataType::Float64);
    assert_eq!(schema.field(2).data_type(), &DataType::Utf8);
    assert_eq!(schema.field(3).data_type(), &DataType::Boolean);
    assert_eq!(schema.field(4).data_type(), &DataType::Date32);
    assert_eq!(
        schema.field(5).data_type(),
        &DataType::Timestamp(arrow::datatypes::TimeUnit::Microsecond, None)
    );

    let jsonl = convert_to(&arrow, OutputFormat::Jsonl);
    let text = std::fs::read_to_string(&jsonl).unwrap();
    let rows: Vec<serde_json::Value> = text
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert_eq!(
        rows[0],
        serde_json::json!({
            "id": 1, "price": 19.99, "name": "Amina", "active": true,
            "joined": "2024-01-15", "seen": "2024-01-15T10:30:00",
        })
    );
    assert_eq!(
        rows[1],
        serde_json::json!({
            "id": 2, "price": null, "name": "Omar", "active": false,
            "joined": "2023-06-01", "seen": "2023-06-01T00:00:01",
        })
    );
}

const NESTED_SAMPLE: &str = r#"[
    {"id": 1, "tags": ["a", "b"], "meta": {"k": 1, "name": "x"}},
    {"id": 2, "tags": ["c"], "meta": {"k": 2, "name": "y"}}
]"#;

#[test]
fn nested_json_becomes_a_real_arrow_struct_and_list() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "nested.json", NESTED_SAMPLE);
    let schema = arrow_schema(&convert_to(&input, OutputFormat::Arrow));

    assert_eq!(schema.field(0).data_type(), &DataType::Int64);

    let DataType::List(item) = schema.field(1).data_type() else {
        panic!("tags should be a list, got {:?}", schema.field(1));
    };
    assert_eq!(item.data_type(), &DataType::Utf8);

    let DataType::Struct(fields) = schema.field(2).data_type() else {
        panic!("meta should be a struct, got {:?}", schema.field(2));
    };
    assert_eq!(fields.len(), 2);
    assert_eq!(fields[0].name(), "k");
    assert_eq!(fields[0].data_type(), &DataType::Int64);
    assert_eq!(fields[1].name(), "name");
    assert_eq!(fields[1].data_type(), &DataType::Utf8);
}

#[test]
fn nested_arrow_round_trips_to_real_json_values() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "nested.json", NESTED_SAMPLE);
    let arrow = convert_to(&input, OutputFormat::Arrow);
    let jsonl = convert_to(&arrow, OutputFormat::Jsonl);
    let text = std::fs::read_to_string(&jsonl).unwrap();
    let first: serde_json::Value = serde_json::from_str(text.lines().next().unwrap()).unwrap();
    assert_eq!(first["id"], serde_json::json!(1));
    assert_eq!(first["tags"], serde_json::json!(["a", "b"]));
    assert_eq!(first["meta"], serde_json::json!({"k": 1, "name": "x"}));
}

#[test]
fn nested_arrow_flattens_to_json_text_for_csv() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "nested.json", NESTED_SAMPLE);
    let arrow = convert_to(&input, OutputFormat::Arrow);
    let csv = convert_to(&arrow, OutputFormat::Csv);
    let text = std::fs::read_to_string(&csv).unwrap();
    let first_data_line = text.lines().nth(1).unwrap();
    assert!(
        first_data_line.contains(r#"[""a"",""b""]"#) || first_data_line.contains(r#"["a","b"]"#),
        "expected the tags list JSON-encoded into one CSV cell, got: {first_data_line}"
    );
}

#[test]
fn feather_extension_reads_the_same_bytes_as_arrow() {
    let dir = tempfile::tempdir().unwrap();
    let csv = write_file(dir.path(), "people.csv", "id,name\n1,Amina\n2,Omar\n");
    let arrow = convert_to(&csv, OutputFormat::Arrow);
    let feather = dir.path().join("people.feather");
    std::fs::copy(&arrow, &feather).unwrap();

    let via_arrow = inspect(&arrow);
    let via_feather = inspect(&feather);
    assert_eq!(
        via_arrow.columns.len(),
        via_feather.columns.len(),
        "same file, same schema regardless of extension"
    );
    assert_eq!(via_feather.sample, via_arrow.sample);
}

#[test]
fn arrow_to_arrow_is_rejected_as_a_no_op() {
    let dir = tempfile::tempdir().unwrap();
    let csv = write_file(dir.path(), "people.csv", "id,name\n1,Amina\n");
    let arrow = convert_to(&csv, OutputFormat::Arrow);
    let output = dir.path().join("out.arrow");
    let options = ConvertOptions {
        to: OutputFormat::Arrow,
        ..Default::default()
    };
    let err = convert(&arrow, &output, &options, |_| {}).unwrap_err();
    assert!(matches!(err, IqlebError::UnsupportedConversion { .. }));
    assert!(err.to_string().contains("already in that format"));
}

#[test]
fn a_foreign_arrow_file_with_narrow_types_normalizes_instead_of_erroring() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("foreign.arrow");

    let ints = Arc::new(Int32Array::from(vec![7, 8])) as arrow::array::ArrayRef;
    let floats = Arc::new(Float32Array::from(vec![1.5f32, 2.5f32])) as arrow::array::ArrayRef;
    let long_strings =
        Arc::new(LargeStringArray::from(vec!["alpha", "beta"])) as arrow::array::ArrayRef;
    let dict_values: DictionaryArray<Int32Type> = DictionaryArray::new(
        Int32Array::from(vec![0, 1]),
        Arc::new(StringArray::from(vec!["red", "blue"])),
    );
    let dict_col = Arc::new(dict_values) as arrow::array::ArrayRef;

    let schema = Arc::new(Schema::new(vec![
        Field::new("n", DataType::Int32, true),
        Field::new("f", DataType::Float32, true),
        Field::new("s", DataType::LargeUtf8, true),
        Field::new(
            "color",
            DataType::Dictionary(Box::new(DataType::Int32), Box::new(DataType::Utf8)),
            true,
        ),
    ]));
    let batch = RecordBatch::try_new(schema, vec![ints, floats, long_strings, dict_col]).unwrap();

    std::fs::write(&path, ipc_file(&batch)).unwrap();

    let info = iqleb_core::inspect(&path, None).unwrap();
    assert_eq!(info.columns[0].ui_type.to_string(), "integer");
    assert_eq!(info.columns[1].ui_type.to_string(), "float");
    assert_eq!(info.columns[2].ui_type.to_string(), "string");
    assert_eq!(info.columns[3].ui_type.to_string(), "string");
    assert_eq!(info.sample[0][0], Some("7".to_string()));
    assert_eq!(info.sample[1][0], Some("8".to_string()));
    assert_eq!(info.sample[0][2], Some("alpha".to_string()));
    assert_eq!(info.sample[0][3], Some("red".to_string()));
    assert_eq!(info.sample[1][3], Some("blue".to_string()));
}
