use super::avro_support::{csv_cells, write_avro};
use crate::common::{convert_to, inspect};
use apache_avro::types::Value;
use apache_avro::Codec;
use iqleb_core::OutputFormat;
use std::path::{Path, PathBuf};

const FLAT: &str = r#"{"type":"record","name":"r","fields":[{"name":"t","type":{"type":"long","logicalType":"time-micros"}}]}"#;
const MILLIS: &str = r#"{"type":"record","name":"r","fields":[{"name":"t","type":{"type":"int","logicalType":"time-millis"}}]}"#;
const NULLABLE: &str = r#"{"type":"record","name":"r","fields":[{"name":"t","type":["null",{"type":"long","logicalType":"time-micros"}]}]}"#;
const NESTED: &str = r#"{"type":"record","name":"r","fields":[
  {"name":"items","type":{"type":"array","items":{"type":"long","logicalType":"time-micros"}}},
  {"name":"attrs","type":{"type":"map","values":{"type":"long","logicalType":"time-micros"}}},
  {"name":"inner","type":{"type":"record","name":"in","fields":[{"name":"t","type":{"type":"long","logicalType":"time-micros"}}]}}
]}"#;

const CASES: [(i64, &str); 11] = [
    (82_018_969_000, "22:46:58.969"),
    (3_723_123_456, "01:02:03.123456"),
    (3_723_500_000, "01:02:03.500"),
    (3_723_000_000, "01:02:03"),
    (3_723_000_001, "01:02:03.000001"),
    (3_723_100_000, "01:02:03.100"),
    (3_723_120_000, "01:02:03.120"),
    (86_399_999_999, "23:59:59.999999"),
    (0, "00:00:00"),
    (3_723_000_100, "01:02:03.000100"),
    (3_723_001_000, "01:02:03.001"),
];

fn write(dir: &Path, schema: &str, rows: Vec<Value>) -> PathBuf {
    let path = dir.join("t.avro");
    write_avro(&path, schema, rows, Codec::Null);
    path
}

fn flat_rows(schema_union: bool) -> Vec<Value> {
    CASES
        .iter()
        .map(|(micros, _)| {
            let value = Value::TimeMicros(*micros);
            let value = if schema_union {
                Value::Union(1, Box::new(value))
            } else {
                value
            };
            Value::Record(vec![("t".into(), value)])
        })
        .collect()
}

fn expected_lines() -> Vec<&'static str> {
    CASES.iter().map(|(_, text)| *text).collect()
}

#[test]
fn time_micros_csv_prints_the_shortest_of_zero_three_or_six_digits() {
    let dir = tempfile::tempdir().unwrap();
    let path = write(dir.path(), FLAT, flat_rows(false));
    assert_eq!(csv_cells(&path), expected_lines());
}

#[test]
fn time_micros_jsonl_prints_the_shortest_of_zero_three_or_six_digits() {
    let dir = tempfile::tempdir().unwrap();
    let path = write(dir.path(), FLAT, flat_rows(false));
    let jsonl = convert_to(&path, OutputFormat::Jsonl);
    let lines: Vec<String> = std::fs::read_to_string(jsonl)
        .unwrap()
        .lines()
        .map(|line| {
            let value: serde_json::Value = serde_json::from_str(line).unwrap();
            value["t"].as_str().unwrap().to_string()
        })
        .collect();
    assert_eq!(lines, expected_lines());
}

#[test]
fn nullable_time_micros_follows_the_same_rule() {
    let dir = tempfile::tempdir().unwrap();
    let path = write(dir.path(), NULLABLE, flat_rows(true));
    assert_eq!(csv_cells(&path), expected_lines());
}

#[test]
fn time_micros_inspect_sample_min_and_max_follow_the_rule() {
    let dir = tempfile::tempdir().unwrap();
    let rows = [82_018_969_000, 3_723_123_456, 3_723_500_000, 3_723_000_000]
        .into_iter()
        .map(|micros| Value::Record(vec![("t".into(), Value::TimeMicros(micros))]))
        .collect();
    let path = write(dir.path(), FLAT, rows);
    let info = inspect(&path);
    let sample: Vec<_> = info
        .sample
        .iter()
        .map(|row| row[0].clone().unwrap())
        .collect();
    assert_eq!(
        sample,
        [
            "22:46:58.969",
            "01:02:03.123456",
            "01:02:03.500",
            "01:02:03"
        ]
    );
    assert_eq!(info.columns[0].stats.max.as_deref(), Some("22:46:58.969"));
    assert_eq!(info.columns[0].stats.min.as_deref(), Some("01:02:03"));
}

#[test]
fn time_micros_leaves_in_arrays_maps_and_records_follow_the_rule() {
    let dir = tempfile::tempdir().unwrap();
    let row = Value::Record(vec![
        (
            "items".into(),
            Value::Array(vec![
                Value::TimeMicros(82_018_969_000),
                Value::TimeMicros(3_723_123_456),
            ]),
        ),
        (
            "attrs".into(),
            Value::Map([("k".to_string(), Value::TimeMicros(3_723_500_000))].into()),
        ),
        (
            "inner".into(),
            Value::Record(vec![("t".into(), Value::TimeMicros(3_723_000_000))]),
        ),
    ]);
    let path = write(dir.path(), NESTED, vec![row]);
    let jsonl = convert_to(&path, OutputFormat::Jsonl);
    let value: serde_json::Value = serde_json::from_str(
        std::fs::read_to_string(jsonl)
            .unwrap()
            .lines()
            .next()
            .unwrap(),
    )
    .unwrap();
    assert_eq!(
        value,
        serde_json::json!({
            "items": ["22:46:58.969", "01:02:03.123456"],
            "attrs": {"k": "01:02:03.500"},
            "inner": {"t": "01:02:03"}
        })
    );
    let info = inspect(&path);
    let sample = info.sample[0][0].clone().unwrap();
    assert!(
        sample.contains("22:46:58.969") && !sample.contains("969000"),
        "{sample}"
    );
}

#[test]
fn time_millis_keeps_its_three_digit_fraction() {
    let dir = tempfile::tempdir().unwrap();
    let rows = [3_723_004, 3_723_500, 3_723_000, 86_399_999, 0]
        .into_iter()
        .map(|millis| Value::Record(vec![("t".into(), Value::TimeMillis(millis))]))
        .collect();
    let path = write(dir.path(), MILLIS, rows);
    assert_eq!(
        csv_cells(&path),
        [
            "01:02:03.004",
            "01:02:03.500",
            "01:02:03",
            "23:59:59.999",
            "00:00:00"
        ]
    );
}
