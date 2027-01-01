use crate::common;
use crate::common::parquet_footer::parquet_bytes;

use common::{convert_to, inspect, schema_of, write_file};
use iqleb_core::{convert, ConvertOptions, OutputFormat};

#[test]
fn nested_json_values_survive_a_parquet_round_trip() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "nested.json",
        r#"[
            {"id": 1, "tags": ["a", "b"], "meta": {"k": 1, "nested": {"deep": true}}},
            {"id": 2, "tags": [], "meta": {"k": 2, "extra": null}}
        ]"#,
    );
    let parquet = convert_to(&input, OutputFormat::Parquet);
    let info = inspect(&parquet);
    assert_eq!(info.columns[1].ui_type.to_string(), "nested");
    assert_eq!(info.columns[2].ui_type.to_string(), "nested");
    assert_eq!(info.sample[0][1], Some(r#"["a","b"]"#.to_string()));
    assert_eq!(
        info.sample[0][2],
        Some(r#"{"k":1,"nested":{"deep":true},"extra":null}"#.to_string())
    );
}

#[test]
fn u64_overflow_in_json_makes_string_column() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "big.json",
        r#"[{"n": 9223372036854775808}, {"n": 1}]"#,
    );
    let info = inspect(&convert_to(&input, OutputFormat::Parquet));
    assert_eq!(info.columns[0].ui_type.to_string(), "string");
    assert_eq!(info.sample[0][0], Some("9223372036854775808".to_string()));
}

#[test]
fn json_mixed_bool_and_number_becomes_string() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "mix.json", r#"[{"v": true}, {"v": 3}]"#);
    let info = inspect(&convert_to(&input, OutputFormat::Parquet));
    assert_eq!(info.columns[0].ui_type.to_string(), "string");
    assert_eq!(info.sample[0][0], Some("true".to_string()));
    assert_eq!(info.sample[1][0], Some("3".to_string()));
}

#[test]
fn jsonl_with_utf8_bom_converts() {
    let dir = tempfile::tempdir().unwrap();
    let mut content = vec![0xEF, 0xBB, 0xBF];
    content.extend_from_slice(b"{\"a\": 1}\n{\"a\": 2}\n");
    let input = write_file(dir.path(), "bom.jsonl", content);
    let info = inspect(&convert_to(&input, OutputFormat::Parquet));
    assert_eq!(info.row_count, Some(2));
    assert_eq!(info.columns[0].name, "a");
    assert_eq!(info.columns[0].ui_type.to_string(), "integer");
}

#[test]
fn malformed_jsonl_line_reports_line_number() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "bad.jsonl",
        "{\"a\": 1}\nnot json at all\n{\"a\": 3}\n",
    );
    let output = dir.path().join("bad.parquet");
    let err = convert(&input, &output, &ConvertOptions::default(), |_| {}).unwrap_err();
    assert!(err.to_string().contains("line 2"), "got: {err}");
}

#[test]
fn malformed_jsonl_line_reports_one_file_position() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "j4.jsonl", "{\"a\":1}\n{\"a\":2}\n{\"a\" 3}\n");
    let output = dir.path().join("j4.csv");
    let err = convert(&input, &output, &ConvertOptions::default(), |_| {}).unwrap_err();
    assert_eq!(
        err.to_string(),
        format!(
            "'{}' isn't valid — expected JSONL: the line is damaged or not valid JSON at line 3, col 6",
            input.display()
        )
    );
}

#[test]
fn records_without_keys_are_empty_input() {
    let dir = tempfile::tempdir().unwrap();
    for (name, content) in [
        ("empty_objs.json", "[{},{}]"),
        ("empty_objs.jsonl", "{}\n{}\n"),
    ] {
        let input = write_file(dir.path(), name, content);
        let refused = (
            "empty-input",
            format!("'{}' contains no data to convert.", input.display()),
        );
        for to in [OutputFormat::Csv, OutputFormat::Parquet] {
            let output = dir.path().join(format!("out.{}", to.extension()));
            let options = ConvertOptions {
                to,
                ..Default::default()
            };
            let err = convert(&input, &output, &options, |_| {}).unwrap_err();
            assert_eq!((err.kind(), err.to_string()), refused, "{name} to {to}");
            assert!(!output.exists(), "{name} to {to}");
        }
        let err = iqleb_core::inspect(&input, None).unwrap_err();
        assert_eq!((err.kind(), err.to_string()), refused, "inspect {name}");
    }
}

#[test]
fn a_record_with_a_key_among_empty_records_still_converts() {
    let dir = tempfile::tempdir().unwrap();
    for (name, content) in [
        ("one_key.json", r#"[{},{"a":1}]"#),
        ("one_key.jsonl", "{}\n{\"a\":1}\n"),
    ] {
        let input = write_file(dir.path(), name, content);
        for info in [
            inspect(&input),
            inspect(&convert_to(&input, OutputFormat::Parquet)),
        ] {
            assert_eq!(
                schema_of(&info),
                vec![("a".into(), "integer".into())],
                "{name}"
            );
            assert_eq!(info.row_count, Some(2), "{name}");
            assert_eq!(
                info.sample,
                vec![vec![None], vec![Some("1".into())]],
                "{name}"
            );
        }
    }
}

#[test]
fn parquet_to_json_maps_nan_and_infinity_to_strings() {
    use arrow::array::{ArrayRef, Float64Array, RecordBatch};
    use std::sync::Arc;

    let dir = tempfile::tempdir().unwrap();
    let parquet_path = dir.path().join("floats.parquet");
    let values = Float64Array::from(vec![
        Some(1.5),
        Some(f64::NAN),
        Some(f64::INFINITY),
        Some(f64::NEG_INFINITY),
        None,
    ]);
    let batch = RecordBatch::try_from_iter(vec![("v", Arc::new(values) as ArrayRef)]).unwrap();
    std::fs::write(&parquet_path, parquet_bytes(&batch, None)).unwrap();

    let json_path = convert_to(&parquet_path, OutputFormat::Json);
    let text = std::fs::read_to_string(&json_path).unwrap();
    let parsed: serde_json::Value = serde_json::from_str(&text).expect("output must be valid JSON");
    let rows = parsed.as_array().unwrap();
    assert_eq!(rows[0]["v"], serde_json::json!(1.5));
    assert_eq!(rows[1]["v"], serde_json::json!("NaN"));
    assert_eq!(rows[2]["v"], serde_json::json!("inf"));
    assert_eq!(rows[3]["v"], serde_json::json!("-inf"));
    assert_eq!(rows[4]["v"], serde_json::Value::Null);
}

#[test]
fn csv_to_parquet_to_jsonl_round_trip_preserves_values() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "trip.csv",
        "id,name,when\n1,Amina,2024-01-15T10:30:00\n2,Omar,2024-02-01T00:00:00\n",
    );
    let parquet = convert_to(&input, OutputFormat::Parquet);
    let jsonl = convert_to(&parquet, OutputFormat::Jsonl);
    let text = std::fs::read_to_string(&jsonl).unwrap();
    let first: serde_json::Value = serde_json::from_str(text.lines().next().unwrap()).unwrap();
    assert_eq!(first["id"], serde_json::json!(1));
    assert_eq!(first["name"], serde_json::json!("Amina"));
    assert_eq!(first["when"], serde_json::json!("2024-01-15T10:30:00"));
}
