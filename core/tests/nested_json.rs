use crate::common;
use crate::common::parquet_footer::parquet_bytes;

use arrow::array::{
    ArrayRef, Float32Array, Int16Builder, Int32Array, ListBuilder, RecordBatch, StructArray,
    UInt64Array,
};
use arrow::datatypes::{DataType, Field};
use common::{convert_to, inspect, schema_of, write_file};
use iqleb_core::{allowed_outputs, InputFormat, OutputFormat};
use parquet::arrow::arrow_reader::ParquetRecordBatchReaderBuilder;
use std::path::Path;
use std::sync::Arc;

fn parquet_schema(path: &Path) -> arrow::datatypes::SchemaRef {
    let file = std::fs::File::open(path).expect("open parquet");
    ParquetRecordBatchReaderBuilder::try_new(file)
        .expect("read parquet metadata")
        .schema()
        .clone()
}

const SAMPLE: &str = r#"[
    {"id": 1, "tags": ["a", "b"], "meta": {"k": 1, "name": "x"}},
    {"id": 2, "tags": ["c"], "meta": {"k": 2, "name": "y"}}
]"#;

#[test]
fn parquet_numeric_structs_and_lists_survive_json_and_flat_outputs() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("numbers.parquet");
    let fields = StructArray::from(vec![
        (
            Arc::new(Field::new("count", DataType::Int32, true)),
            Arc::new(Int32Array::from(vec![42])) as ArrayRef,
        ),
        (
            Arc::new(Field::new("id", DataType::UInt64, true)),
            Arc::new(UInt64Array::from(vec![64])) as ArrayRef,
        ),
        (
            Arc::new(Field::new("ratio", DataType::Float32, true)),
            Arc::new(Float32Array::from(vec![1.5])) as ArrayRef,
        ),
    ]);
    let mut numbers = ListBuilder::new(Int16Builder::new());
    numbers.values().append_value(-16);
    numbers.values().append_value(16);
    numbers.append(true);
    let batch = RecordBatch::try_from_iter(vec![
        ("fields", Arc::new(fields) as ArrayRef),
        ("numbers", Arc::new(numbers.finish()) as ArrayRef),
    ])
    .unwrap();
    std::fs::write(&input, parquet_bytes(&batch, None)).unwrap();

    let expected_fields = serde_json::json!({"count": 42, "id": 64, "ratio": 1.5});
    let expected_numbers = serde_json::json!([-16, 16]);
    let json = convert_to(&input, OutputFormat::Json);
    let rows: Vec<serde_json::Value> =
        serde_json::from_str(&std::fs::read_to_string(json).unwrap()).unwrap();
    assert_eq!(rows[0]["fields"], expected_fields);
    assert_eq!(rows[0]["numbers"], expected_numbers);

    let jsonl = convert_to(&input, OutputFormat::Jsonl);
    let row: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(jsonl).unwrap()).unwrap();
    assert_eq!(row["fields"], expected_fields);
    assert_eq!(row["numbers"], expected_numbers);

    for output in [OutputFormat::Csv, OutputFormat::Tsv, OutputFormat::Xlsx] {
        let path = convert_to(&input, output);
        let sample = inspect(&path).sample;
        assert_eq!(
            sample[0][0],
            Some(r#"{"count":42,"id":64,"ratio":1.5}"#.to_string()),
            "{output:?}"
        );
        assert_eq!(sample[0][1], Some("[-16,16]".to_string()), "{output:?}");
    }
}

#[test]
fn a_nested_json_column_becomes_a_real_parquet_struct_and_list() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "nested.json", SAMPLE);
    let schema = parquet_schema(&convert_to(&input, OutputFormat::Parquet));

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
fn nested_jsonl_to_json_preserves_nesting() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "nested.jsonl",
        "{\"id\": 1, \"tags\": [\"a\", \"b\"], \"meta\": {\"k\": 1, \"name\": \"x\"}}\n\
         {\"id\": 2, \"tags\": [\"c\"], \"meta\": {\"k\": 2, \"name\": \"y\"}}\n",
    );
    let back = convert_to(&input, OutputFormat::Json);
    let rows: Vec<serde_json::Value> =
        serde_json::from_str(&std::fs::read_to_string(&back).unwrap()).unwrap();

    assert_eq!(rows[0]["meta"], serde_json::json!({"k": 1, "name": "x"}));
    assert_eq!(rows[0]["tags"], serde_json::json!(["a", "b"]));
    assert_eq!(rows[1]["meta"]["name"], serde_json::json!("y"));
}

#[test]
fn nested_json_round_trips_through_parquet_unchanged() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "nested.json", SAMPLE);
    let parquet = convert_to(&input, OutputFormat::Parquet);
    let back = convert_to(&parquet, OutputFormat::Json);
    let rows: Vec<serde_json::Value> =
        serde_json::from_str(&std::fs::read_to_string(&back).unwrap()).unwrap();

    assert_eq!(rows[0]["meta"], serde_json::json!({"k": 1, "name": "x"}));
    assert_eq!(rows[0]["tags"], serde_json::json!(["a", "b"]));
    assert_eq!(rows[1]["meta"]["name"], serde_json::json!("y"));
}

#[test]
fn nested_json_to_jsonl_preserves_nesting() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "nested.json", SAMPLE);
    let out = convert_to(&input, OutputFormat::Jsonl);
    let text = std::fs::read_to_string(&out).unwrap();
    let first: serde_json::Value = serde_json::from_str(text.lines().next().unwrap()).unwrap();
    assert_eq!(first["meta"], serde_json::json!({"k": 1, "name": "x"}));
    assert_eq!(first["tags"], serde_json::json!(["a", "b"]));
}

#[test]
fn a_jsonl_input_gets_real_nesting_too() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "nested.jsonl",
        "{\"id\": 1, \"meta\": {\"k\": 1}}\n{\"id\": 2, \"meta\": {\"k\": 2}}\n",
    );
    let schema = parquet_schema(&convert_to(&input, OutputFormat::Parquet));
    assert!(
        matches!(schema.field(1).data_type(), DataType::Struct(_)),
        "meta should be a struct, got {:?}",
        schema.field(1)
    );
}

#[test]
fn csv_output_flattens_nested_columns_to_json_text() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "nested.json", SAMPLE);
    let out = convert_to(&input, OutputFormat::Csv);
    let text = std::fs::read_to_string(&out).unwrap();
    let mut lines = text.lines();

    assert_eq!(lines.next().unwrap(), "id,tags,meta");
    let row = lines.next().unwrap();
    assert!(
        row.contains(r#"""k"":1"#),
        "expected JSON-encoded struct in the CSV row, got: {row}"
    );
    assert!(
        row.contains(r#"""a"",""b"""#),
        "expected JSON-encoded list in the CSV row, got: {row}"
    );
}

#[test]
fn xlsx_output_flattens_nested_columns_too() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "nested.json", SAMPLE);
    let out = convert_to(&input, OutputFormat::Xlsx);
    let info = inspect(&out);
    assert_eq!(info.columns[1].ui_type.to_string(), "string");
    assert_eq!(info.columns[2].ui_type.to_string(), "string");
    assert_eq!(info.sample[0][2], Some(r#"{"k":1,"name":"x"}"#.to_string()));
}

#[test]
fn inspect_reports_a_nested_json_column_as_nested() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "nested.json", SAMPLE);
    let info = inspect(&input);
    assert_eq!(info.columns[0].ui_type.to_string(), "integer");
    assert_eq!(info.columns[1].ui_type.to_string(), "nested");
    assert_eq!(info.columns[2].ui_type.to_string(), "nested");
    assert_eq!(info.sample[0][2], Some(r#"{"k":1,"name":"x"}"#.to_string()));
}

#[test]
fn a_column_mixing_nested_and_scalar_values_falls_back_to_text() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "mixed.json",
        r#"[{"v": {"k": 1}}, {"v": "plain"}]"#,
    );
    let info = inspect(&input);
    assert_eq!(info.columns[0].ui_type.to_string(), "string");
    assert_eq!(info.sample[0][0], Some(r#"{"k":1}"#.to_string()));
    assert_eq!(info.sample[1][0], Some("plain".to_string()));

    let schema = parquet_schema(&convert_to(&input, OutputFormat::Parquet));
    assert_eq!(schema.field(0).data_type(), &DataType::Utf8);
}

#[test]
fn conflicting_shapes_inside_a_struct_fall_back_to_text() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "conflict.json",
        r#"[{"v": {"k": {"deep": 1}}}, {"v": {"k": 7}}]"#,
    );
    let info = inspect(&input);
    assert_eq!(info.columns[0].ui_type.to_string(), "string");
    assert_eq!(info.sample[1][0], Some(r#"{"k":7}"#.to_string()));
}

#[test]
fn a_struct_field_that_is_always_null_becomes_a_text_field() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "nulls.json",
        r#"[{"v": {"k": null}}, {"v": {"k": null}}]"#,
    );
    let schema = parquet_schema(&convert_to(&input, OutputFormat::Parquet));
    let DataType::Struct(fields) = schema.field(0).data_type() else {
        panic!("v should stay a struct, got {:?}", schema.field(0));
    };
    assert_eq!(fields[0].data_type(), &DataType::Utf8);
}

#[test]
fn deeply_nested_values_survive() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "deep.json",
        r#"[{"a": {"b": {"c": [{"d": 1}, {"d": 2}]}}}]"#,
    );
    let back = convert_to(&input, OutputFormat::Jsonl);
    let text = std::fs::read_to_string(&back).unwrap();
    let row: serde_json::Value = serde_json::from_str(text.lines().next().unwrap()).unwrap();
    assert_eq!(row["a"]["b"]["c"][1]["d"], serde_json::json!(2));

    let schema = parquet_schema(&convert_to(&input, OutputFormat::Parquet));
    let DataType::Struct(a) = schema.field(0).data_type() else {
        panic!("a should be a struct");
    };
    let DataType::Struct(b) = a[0].data_type() else {
        panic!("a.b should be a struct");
    };
    assert!(matches!(b[0].data_type(), DataType::List(_)));
}

#[test]
fn an_empty_list_keeps_its_element_type_from_the_other_rows() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "empty.json",
        r#"[{"tags": []}, {"tags": ["a"]}]"#,
    );
    let schema = parquet_schema(&convert_to(&input, OutputFormat::Parquet));
    let DataType::List(item) = schema.field(0).data_type() else {
        panic!("tags should be a list, got {:?}", schema.field(0));
    };
    assert_eq!(item.data_type(), &DataType::Utf8);
}

#[test]
fn a_null_nested_value_stays_null_rather_than_becoming_an_empty_struct() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "nullable.json",
        r#"[{"meta": {"k": 1}}, {"meta": null}]"#,
    );
    let back = convert_to(
        &convert_to(&input, OutputFormat::Parquet),
        OutputFormat::Jsonl,
    );
    let text = std::fs::read_to_string(&back).unwrap();
    let second: serde_json::Value = serde_json::from_str(text.lines().nth(1).unwrap()).unwrap();
    assert_eq!(second["meta"], serde_json::Value::Null);
}

#[test]
fn json_and_jsonl_convert_mixed_nested_values_alike() {
    let cases: [(&str, &[&str]); 5] = [
        ("list_mix", &[r#"{"id":1,"tags":[1,"x",true,2.5]}"#]),
        (
            "list_rows",
            &[r#"{"id":1,"tags":[1]}"#, r#"{"id":2,"tags":["x"]}"#],
        ),
        (
            "obj_mix",
            &[
                r#"{"id":1,"attrs":{"size":1}}"#,
                r#"{"id":2,"attrs":{"size":"L"}}"#,
            ],
        ),
        (
            "nested_u64",
            &[r#"{"id":1,"n":{"big":18446744073709551615}}"#],
        ),
        (
            "beside_text_column",
            &[
                r#"{"tags":[1,"x"],"mixed":{"k":1}}"#,
                r#"{"tags":["y"],"mixed":"s"}"#,
            ],
        ),
    ];
    let targets: Vec<OutputFormat> = allowed_outputs(InputFormat::Json)
        .iter()
        .copied()
        .filter(|to| allowed_outputs(InputFormat::Jsonl).contains(to))
        .collect();
    let seen = |path: &Path| {
        let info = inspect(path);
        (schema_of(&info), info.sample)
    };
    for (name, records) in cases {
        let (json_dir, jsonl_dir) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let json = write_file(
            json_dir.path(),
            &format!("{name}.json"),
            format!("[{}]", records.join(",")),
        );
        let jsonl = write_file(
            jsonl_dir.path(),
            &format!("{name}.jsonl"),
            records.join("\n"),
        );
        assert_eq!(seen(&json), seen(&jsonl), "{name}");
        for &to in &targets {
            assert_eq!(
                seen(&convert_to(&json, to)),
                seen(&convert_to(&jsonl, to)),
                "{name} to {to}"
            );
        }
    }
}
