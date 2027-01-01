use super::avro_support::{record, write_avro};
use crate::common;
use apache_avro::types::Value;
use apache_avro::Codec;
use common::{convert_to, inspect, schema_of};
use iqleb_core::OutputFormat;
use std::collections::HashMap;

const NESTED_SCHEMA: &str = r#"
{
  "type": "record",
  "name": "NestedRow",
  "fields": [
    {"name": "id", "type": "int"},
    {"name": "tags", "type": {"type": "array", "items": "string"}},
    {"name": "meta", "type": {
      "type": "record",
      "name": "Meta",
      "fields": [
        {"name": "rank", "type": "long"},
        {"name": "label", "type": "string"}
      ]
    }},
    {"name": "attrs", "type": {"type": "map", "values": "long"}},
    {"name": "choice", "type": ["int", "string"]}
  ]
}
"#;

#[test]
fn nested_values_stay_nested_and_general_unions_become_text() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("nested.avro");
    write_avro(
        &path,
        NESTED_SCHEMA,
        [
            record([
                ("id", Value::Int(1)),
                (
                    "tags",
                    Value::Array(vec![Value::String("a".into()), Value::String("b".into())]),
                ),
                (
                    "meta",
                    record([
                        ("rank", Value::Long(7)),
                        ("label", Value::String("first".into())),
                    ]),
                ),
                (
                    "attrs",
                    Value::Map(HashMap::from([("x".into(), Value::Long(9))])),
                ),
                ("choice", Value::Union(0, Box::new(Value::Int(42)))),
            ]),
            record([
                ("id", Value::Int(2)),
                ("tags", Value::Array(vec![Value::String("c".into())])),
                (
                    "meta",
                    record([
                        ("rank", Value::Long(8)),
                        ("label", Value::String("second".into())),
                    ]),
                ),
                (
                    "attrs",
                    Value::Map(HashMap::from([("y".into(), Value::Long(10))])),
                ),
                (
                    "choice",
                    Value::Union(1, Box::new(Value::String("forty-three".into()))),
                ),
            ]),
        ],
        Codec::Null,
    );

    let info = inspect(&path);
    assert_eq!(
        schema_of(&info),
        vec![
            ("id".into(), "integer".into()),
            ("tags".into(), "nested".into()),
            ("meta".into(), "nested".into()),
            ("attrs".into(), "nested".into()),
            ("choice".into(), "string".into()),
        ]
    );

    let jsonl = convert_to(&path, OutputFormat::Jsonl);
    let rows: Vec<serde_json::Value> = std::fs::read_to_string(jsonl)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(rows[0]["tags"], serde_json::json!(["a", "b"]));
    assert_eq!(
        rows[0]["meta"],
        serde_json::json!({"rank": 7, "label": "first"})
    );
    assert_eq!(rows[0]["attrs"], serde_json::json!({"x": 9}));
    assert_eq!(rows[0]["choice"], serde_json::json!("42"));
    assert_eq!(rows[1]["choice"], serde_json::json!("forty-three"));

    let csv = convert_to(&path, OutputFormat::Csv);
    let csv = std::fs::read_to_string(csv).unwrap();
    assert!(csv.lines().nth(1).unwrap().contains("["), "{csv}");

    for output in [
        OutputFormat::Parquet,
        OutputFormat::Arrow,
        OutputFormat::Json,
        OutputFormat::Xlsx,
    ] {
        let converted = convert_to(&path, output);
        let reread = iqleb_core::inspect(&converted, None)
            .unwrap_or_else(|error| panic!("nested {output:?} output should re-read: {error}"));
        assert_eq!(reread.sample.len(), 2, "{output:?}");
    }
}

#[test]
fn decimal_scale_survives_a_general_union_text_fallback() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("decimal-union.avro");
    let schema = r#"
    {
      "type": "record",
      "name": "DecimalUnion",
      "fields": [{
        "name": "choice",
        "type": [
          {"type": "bytes", "logicalType": "decimal", "precision": 9, "scale": 2},
          "string"
        ]
      }]
    }
    "#;
    write_avro(
        &path,
        schema,
        [record([(
            "choice",
            Value::Union(
                0,
                Box::new(Value::Decimal(apache_avro::Decimal::from(vec![0x30, 0x39]))),
            ),
        )])],
        Codec::Null,
    );

    let info = inspect(&path);
    assert_eq!(info.columns[0].ui_type.to_string(), "string");
    assert_eq!(info.sample[0][0].as_deref(), Some("123.45"));
}

fn general_union_text(field_type: &str, branch: u32, value: Value, format: OutputFormat) -> String {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("union-leaves.avro");
    let schema = format!(
        r#"{{"type":"record","name":"Root","fields":[{{"name":"v","type":{field_type}}}]}}"#
    );
    write_avro(
        &path,
        &schema,
        [record([("v", Value::Union(branch, Box::new(value)))])],
        Codec::Null,
    );
    let output = std::fs::read_to_string(convert_to(&path, format)).unwrap();
    match format {
        OutputFormat::Jsonl => {
            let row: serde_json::Value = serde_json::from_str(output.trim()).unwrap();
            row["v"].as_str().expect("union text").to_string()
        }
        _ => output,
    }
}

#[test]
fn union_float_branches_print_like_plain_float_columns() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("union-float.avro");
    let schema = r#"{"type":"record","name":"Row","fields":[
        {"name":"d","type":"double"},
        {"name":"d_union","type":["double","string"]},
        {"name":"f","type":"float"},
        {"name":"f_union","type":["float","string"]}
    ]}"#;
    let cases: [(f64, f32); 9] = [
        (1e22, 1e22),
        (1e300, f32::MAX),
        (5e-324, 1e-45),
        (-0.0, -0.0),
        (0.1, 0.1),
        (f64::NAN, f32::NAN),
        (f64::INFINITY, f32::NEG_INFINITY),
        (100.0, 100.0),
        (1e-5, 1e-6),
    ];
    let rows = cases.iter().map(|&(double, float)| {
        record([
            ("d", Value::Double(double)),
            ("d_union", Value::Union(0, Box::new(Value::Double(double)))),
            ("f", Value::Float(float)),
            ("f_union", Value::Union(0, Box::new(Value::Float(float)))),
        ])
    });
    write_avro(&path, schema, rows, Codec::Null);
    let output = std::fs::read_to_string(convert_to(&path, OutputFormat::Csv)).unwrap();
    let lines: Vec<Vec<&str>> = output
        .lines()
        .skip(1)
        .map(|line| line.split(',').collect())
        .collect();
    assert_eq!(lines.len(), cases.len());
    for line in &lines {
        assert_eq!(line[0], line[1], "{line:?}");
        assert_eq!(line[2], line[3], "{line:?}");
    }
    assert_eq!(lines[0][1], "1e22");
    assert_eq!(lines[2][1], "5e-324");
    assert_eq!(lines[3][1], "-0.0");
    assert_eq!(lines[4][3], "0.10000000149011612");
}

#[test]
fn general_union_arrays_and_maps_keep_nonfinite_and_null_leaves() {
    let array = r#"["string",{"type":"array","items":["null","double"]}]"#;
    let items = vec![
        Value::Union(1, Box::new(Value::Double(f64::NAN))),
        Value::Union(1, Box::new(Value::Double(f64::INFINITY))),
        Value::Union(1, Box::new(Value::Double(f64::NEG_INFINITY))),
        Value::Union(0, Box::new(Value::Null)),
        Value::Union(1, Box::new(Value::Double(1.5))),
    ];
    let text = general_union_text(array, 1, Value::Array(items), OutputFormat::Jsonl);
    assert_eq!(text, r#"["NaN","inf","-inf",null,1.5]"#);

    let map = r#"["string",{"type":"map","values":"float"}]"#;
    let entries = HashMap::from([
        ("a".to_string(), Value::Float(f32::NAN)),
        ("b".to_string(), Value::Float(f32::NEG_INFINITY)),
    ]);
    let text = general_union_text(map, 1, Value::Map(entries), OutputFormat::Jsonl);
    assert_eq!(text, r#"{"a":"NaN","b":"-inf"}"#);
}

#[test]
fn general_union_records_keep_temporal_text_and_existing_leaf_controls() {
    let schema = r#"["string",{"type":"record","name":"Mixed","fields":[
      {"name":"d","type":{"type":"int","logicalType":"date"}},
      {"name":"ms","type":{"type":"long","logicalType":"timestamp-millis"}},
      {"name":"us","type":{"type":"long","logicalType":"timestamp-micros"}},
      {"name":"whole","type":{"type":"long","logicalType":"timestamp-micros"}},
      {"name":"amount","type":{"type":"bytes","logicalType":"decimal","precision":9,"scale":2}},
      {"name":"blob","type":"bytes"},
      {"name":"gone","type":["null","long"]}
    ]}]"#;
    let value = record([
        ("d", Value::Date(19_723)),
        ("ms", Value::TimestampMillis(1_704_067_200_123)),
        ("us", Value::TimestampMicros(1_704_067_200_000_456)),
        ("whole", Value::TimestampMicros(1_704_067_200_000_000)),
        (
            "amount",
            Value::Decimal(apache_avro::Decimal::from(vec![0x30, 0x39])),
        ),
        ("blob", Value::Bytes(b"hello".to_vec())),
        ("gone", Value::Union(0, Box::new(Value::Null))),
    ]);
    let text = general_union_text(schema, 1, value, OutputFormat::Jsonl);
    let parsed: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(
        parsed,
        serde_json::json!({
            "d": "2024-01-01",
            "ms": "2024-01-01T00:00:00.123",
            "us": "2024-01-01T00:00:00.000456",
            "whole": "2024-01-01T00:00:00",
            "amount": "123.45",
            "blob": "base64:aGVsbG8=",
            "gone": null
        })
    );
}

#[test]
fn general_union_container_leaves_survive_csv_output() {
    let array = r#"["string",{"type":"array","items":"double"}]"#;
    let items = vec![Value::Double(f64::NAN), Value::Double(f64::NEG_INFINITY)];
    let csv = general_union_text(array, 1, Value::Array(items), OutputFormat::Csv);
    assert!(csv.contains(r#"[""NaN"",""-inf""]"#), "{csv}");
}

fn long_map(keys: &[&str]) -> Value {
    Value::Map(
        keys.iter()
            .enumerate()
            .map(|(i, key)| (key.to_string(), Value::Long(i as i64)))
            .collect(),
    )
}

#[test]
fn map_entries_are_written_sorted_by_key_and_conversions_are_byte_identical() {
    let keys = [
        "gamma", "alpha", "theta", "beta", "zeta", "delta", "eta", "epsilon",
    ];
    let schema = r#"{"type":"record","name":"Row","fields":[
        {"name":"id","type":"long"},
        {"name":"attrs","type":{"type":"map","values":"long"}},
        {"name":"items","type":{"type":"array","items":{"type":"map","values":"long"}}},
        {"name":"inner","type":{"type":"record","name":"Inner","fields":[
            {"name":"m","type":{"type":"map","values":"long"}}]}},
        {"name":"opt","type":["null",{"type":"map","values":"long"}]},
        {"name":"mixed","type":["string",{"type":"map","values":"long"}]}
    ]}"#;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("map.avro");
    let row = record([
        ("id", Value::Long(1)),
        ("attrs", long_map(&keys)),
        ("items", Value::Array(vec![long_map(&keys)])),
        ("inner", record([("m", long_map(&keys))])),
        ("opt", Value::Union(1, Box::new(long_map(&keys)))),
        ("mixed", Value::Union(1, Box::new(long_map(&keys)))),
    ]);
    write_avro(&path, schema, [row], Codec::Null);

    let mut sorted = keys;
    sorted.sort_unstable();
    let index = |key: &str| keys.iter().position(|k| *k == key).unwrap();
    let object = sorted
        .iter()
        .map(|key| format!("\"{key}\":{}", index(key)))
        .collect::<Vec<_>>()
        .join(",");
    let expected = format!(
        "{{\"id\":1,\"attrs\":{{{object}}},\"items\":[{{{object}}}],\"inner\":{{\"m\":{{{object}}}}},\"opt\":{{{object}}},\"mixed\":{mixed}}}\n",
        mixed = serde_json::to_string(&format!("{{{object}}}")).unwrap()
    );

    let first_jsonl = std::fs::read(convert_to(&path, OutputFormat::Jsonl)).unwrap();
    assert_eq!(String::from_utf8(first_jsonl.clone()).unwrap(), expected);
    let first_parquet = std::fs::read(convert_to(&path, OutputFormat::Parquet)).unwrap();
    for _ in 0..8 {
        assert_eq!(
            std::fs::read(convert_to(&path, OutputFormat::Jsonl)).unwrap(),
            first_jsonl
        );
        assert_eq!(
            std::fs::read(convert_to(&path, OutputFormat::Parquet)).unwrap(),
            first_parquet
        );
    }
}
