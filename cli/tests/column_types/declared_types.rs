use super::support::*;
use crate::common::{run_on, run_on_two, run_with_stdin, stderr_of, stdout_of, write_file};

#[test]
fn convert_writes_the_declared_parquet_types() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "data.csv", LEADING_ZEROS);
    let output = run_on(
        &[
            "convert",
            "--column-type",
            "id=TEXT",
            "--column-type",
            "qty=Int64",
        ],
        &input,
    );
    assert!(output.status.success(), "{}", stderr_of(&output));
    assert_eq!(
        arrow_types(&dir.path().join("data.parquet")),
        ["Utf8", "Int64"]
    );
    let inspected = run_on(&["inspect", "--json"], dir.path().join("data.parquet"));
    let text = stdout_of(&inspected);
    assert!(
        text.contains("\"001\"") && text.contains("9007199254740993"),
        "{text}"
    );
}

#[test]
fn default_conversion_is_unchanged_without_the_flags() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "data.csv", LEADING_ZEROS);
    let json = run_on(&["convert", "--json"], &input);
    assert!(!stdout_of(&json).contains("columnTypes"));
    let inspected = run_on(&["inspect", "--json"], &input);
    assert!(!stdout_of(&inspected).contains("columnTypes"));
}

#[test]
fn declared_columns_override_all_strings_and_untouched_columns_follow_it() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "data.csv", LEADING_ZEROS);
    let output = run_on(
        &["convert", "--all-strings", "--column-type", "qty=int64"],
        &input,
    );
    assert!(output.status.success(), "{}", stderr_of(&output));
    assert_eq!(
        arrow_types(&dir.path().join("data.parquet")),
        ["Utf8", "Int64"]
    );
}

#[test]
fn convert_json_reports_requested_types_and_fallbacks_without_dropping_rows() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "data.csv", INVALID_VALUE);
    let output = run_on(&["convert", "--json", "--column-type", "qty=int64"], &input);
    assert!(output.status.success(), "{}", stderr_of(&output));
    let report: serde_json::Value = serde_json::from_str(&stdout_of(&output)).unwrap();
    let result = &report["results"][0];
    assert_eq!(result["rows"], 2);
    assert_eq!(
        result["columnTypes"]["requested"],
        serde_json::json!([{"column": "qty", "type": "int64"}])
    );
    assert_eq!(
        result["columnTypes"]["fallbacks"],
        serde_json::json!([{
            "kind": "declaredTypeFallback",
            "key": "Int64",
            "columns": ["qty"],
            "count": 2
        }])
    );
    assert_eq!(
        arrow_types(&dir.path().join("data.parquet")),
        ["Utf8", "Utf8"]
    );
}

#[test]
fn inspect_reports_declared_types_notes_and_json() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "data.csv", INVALID_VALUE);
    let human = run_on(&["inspect", "--column-type", "qty=int64"], &input);
    assert!(human.status.success(), "{}", stderr_of(&human));
    assert!(
        stderr_of(&human).contains("declared Int64"),
        "{}",
        stderr_of(&human)
    );
    let json = run_on(&["inspect", "--json", "--column-type", "qty=int64"], &input);
    let report: serde_json::Value = serde_json::from_str(&stdout_of(&json)).unwrap();
    assert_eq!(
        report["columnTypes"]["fallbacks"][0]["kind"],
        "declaredTypeFallback"
    );
    assert_eq!(report["rowCount"], 2);
    let declared = run_on(&["inspect", "--json", "--column-type", "id=text"], &input);
    let report: serde_json::Value = serde_json::from_str(&stdout_of(&declared)).unwrap();
    assert_eq!(report["columns"][0]["arrowType"], "Utf8");
    assert_eq!(report["columnTypes"]["fallbacks"], serde_json::json!([]));
}

#[test]
fn a_late_invalid_value_still_streams_the_whole_column_as_text() {
    let mut rows = String::from("id,qty\n");
    for id in 0..30_000 {
        rows.push_str(&format!("{id},{id}\n"));
    }
    rows.push_str("30000,oops\n");
    let output = run_with_stdin(
        &[
            "convert",
            "-",
            "--from",
            "csv",
            "--to",
            "jsonl",
            "--column-type",
            "qty=int64",
        ],
        rows,
    );
    assert!(output.status.success(), "{}", stderr_of(&output));
    let text = stdout_of(&output);
    assert_eq!(text.lines().count(), 30_001);
    assert!(
        text.starts_with("{\"id\":0,\"qty\":\"0\"}\n"),
        "{}",
        &text[..40]
    );
    assert!(text.ends_with("{\"id\":30000,\"qty\":\"oops\"}\n"));
    assert!(stderr_of(&output).contains("declared Int64"));
}

#[test]
fn psv_and_txt_inputs_accept_declared_types() {
    let dir = tempfile::tempdir().unwrap();
    let psv = write_file(dir.path(), "a.psv", "id|qty\n001|2\n");
    let txt = write_file(dir.path(), "b.txt", "id,qty\n001,2\n");
    let output = run_on_two(&["convert", "--column-type", "id=text"], &psv, &txt);
    assert!(output.status.success(), "{}", stderr_of(&output));
    assert_eq!(
        arrow_types(&dir.path().join("a.parquet")),
        ["Utf8", "Int64"]
    );
    assert_eq!(
        arrow_types(&dir.path().join("b.parquet")),
        ["Utf8", "Int64"]
    );
}

#[test]
fn json_fallbacks_list_only_declared_columns() {
    let dir = tempfile::tempdir().unwrap();
    let mut rows = String::from("qty,v\n");
    rows.push_str("x,0\n");
    for value in 1..12_000 {
        rows.push_str(&format!("{value},{value}\n"));
    }
    rows.push_str("1,oops\n");
    let input = write_file(dir.path(), "data.csv", rows);
    let output = run_on(&["convert", "--json", "--column-type", "qty=int64"], &input);
    assert!(output.status.success(), "{}", stderr_of(&output));
    let report: serde_json::Value = serde_json::from_str(&stdout_of(&output)).unwrap();
    let result = &report["results"][0];
    assert_eq!(result["notes"].as_array().unwrap().len(), 2, "{result}");
    let fallbacks = result["columnTypes"]["fallbacks"].as_array().unwrap();
    assert_eq!(fallbacks.len(), 1, "{result}");
    assert_eq!(fallbacks[0]["columns"], serde_json::json!(["qty"]));
}
