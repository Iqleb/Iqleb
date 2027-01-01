use crate::common;
use crate::common::options::options_for as to;

use std::fmt::Write as _;
use std::path::Path;

use common::write_file;
use iqleb_core::{convert, CsvOptions, OutputFormat, Progress};
use serde_json::{json, Value};

const SAMPLE_ROWS: usize = 10_000;
const DISCOVERY_TICK: usize = 4_096;

fn converted_rows(output: &Path) -> Vec<Value> {
    let text = std::fs::read_to_string(output).expect("read conversion output");
    serde_json::from_str(&text).expect("output is a JSON array")
}

fn verify_json(input: &Path, output: &Path, rows: u64) -> Result<(), iqleb_core::IqlebError> {
    iqleb_core::verify_output(
        input,
        output,
        OutputFormat::Json,
        rows,
        None,
        &CsvOptions::default(),
        &Default::default(),
    )
}

const FIDELITY_JSONL: &str = concat!(
    r#"{"z_first":1,"int":9223372036854775807,"float":1.5,"nested":{"a":1},"list":[1,2]}"#,
    "\n",
    r#"{"z_first":2,"int":-9223372036854775808,"float":-0.25,"nested":{"b":"two"},"list":[]}"#,
    "\n",
    r#"{"z_first":3,"int":0,"float":0.0,"nested":{"a":3,"b":"three"},"list":[7],"nul":null}"#,
    "\n",
    r#"{"z_first":4,"int":1,"float":2.5,"nested":{},"list":[1],"unicode":"صباح الخير 🌅"}"#,
    "\n",
    r#"{"z_first":5,"int":2,"float":3.5,"nested":{"a":5},"list":[3],"esc\"key":"late"}"#,
    "\n",
);

fn fidelity_expectation() -> Vec<Value> {
    vec![
        json!({
            "z_first": 1, "int": 9223372036854775807i64, "float": 1.5,
            "nested": {"a": 1, "b": null}, "list": [1, 2],
            "nul": null, "unicode": null, "esc\"key": null,
        }),
        json!({
            "z_first": 2, "int": -9223372036854775808i64, "float": -0.25,
            "nested": {"a": null, "b": "two"}, "list": [],
            "nul": null, "unicode": null, "esc\"key": null,
        }),
        json!({
            "z_first": 3, "int": 0, "float": 0.0,
            "nested": {"a": 3, "b": "three"}, "list": [7],
            "nul": null, "unicode": null, "esc\"key": null,
        }),
        json!({
            "z_first": 4, "int": 1, "float": 2.5,
            "nested": {"a": null, "b": null}, "list": [1],
            "nul": null, "unicode": "صباح الخير 🌅", "esc\"key": null,
        }),
        json!({
            "z_first": 5, "int": 2, "float": 3.5,
            "nested": {"a": 5, "b": null}, "list": [3],
            "nul": null, "unicode": null, "esc\"key": "late",
        }),
    ]
}

#[test]
fn every_selected_record_converts_to_its_expected_values() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "fidelity.jsonl", FIDELITY_JSONL);
    let output = dir.path().join("fidelity.json");

    let report = convert(&input, &output, &to(OutputFormat::Json), |_| {}).expect("convert");
    assert_eq!(report.rows, 5);
    assert_eq!(converted_rows(&output), fidelity_expectation());
}

#[test]
fn columns_keep_first_appearance_order_through_discovery() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "order.jsonl", FIDELITY_JSONL);

    let info = iqleb_core::inspect(&input, None).expect("inspect");
    let previewed: Vec<&str> = info.columns.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(
        previewed,
        vec!["z_first", "int", "float", "nested", "list", "nul", "unicode", "esc\"key"],
        "columns appear in the order the records first mention them, not sorted"
    );

    let output = dir.path().join("order.json");
    convert(&input, &output, &to(OutputFormat::Json), |_| {}).expect("convert");
    let first = converted_rows(&output)
        .first()
        .and_then(|row| {
            row.as_object()
                .map(|map| map.keys().cloned().collect::<Vec<_>>())
        })
        .expect("the output has a first row");
    assert_eq!(first, previewed, "conversion writes the same column order");
}

#[test]
fn an_integer_past_the_signed_range_makes_its_column_text() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "unsigned.jsonl",
        "{\"n\":1}\n{\"n\":9223372036854775808}\n",
    );
    let output = dir.path().join("unsigned.json");

    convert(&input, &output, &to(OutputFormat::Json), |_| {}).expect("convert");
    assert_eq!(
        converted_rows(&output),
        vec![json!({"n": "1"}), json!({"n": "9223372036854775808"})],
        "one value beyond i64 makes the whole column text, in both passes"
    );
}

fn large_jsonl(dir: &Path, name: &str, rows: usize) -> std::path::PathBuf {
    let mut text = String::new();
    for index in 0..rows {
        writeln!(text, r#"{{"id":{index},"name":"user_{index}"}}"#).unwrap();
    }
    write_file(dir, name, text)
}

#[test]
fn inspection_does_not_scan_a_whole_large_input() {
    let dir = tempfile::tempdir().unwrap();
    let rows = SAMPLE_ROWS * 3;
    let input = large_jsonl(dir.path(), "big.jsonl", rows);

    let info = iqleb_core::inspect(&input, None).expect("inspect");
    assert_eq!(
        info.row_count, None,
        "a preview that had read to the end would know the row count"
    );
    assert!(
        !info.stats_scope.complete,
        "the preview says its statistics cover only what it read"
    );
    assert!(
        (info.stats_scope.rows as usize) < rows,
        "the preview read {} of {rows} rows",
        info.stats_scope.rows
    );
}

#[test]
fn conversion_reports_discovery_progress_before_its_first_row() {
    let dir = tempfile::tempdir().unwrap();
    let input = large_jsonl(dir.path(), "progress.jsonl", DISCOVERY_TICK * 2);
    let output = dir.path().join("progress.json");

    let mut seen: Vec<Progress> = Vec::new();
    convert(&input, &output, &to(OutputFormat::Json), |p| seen.push(p)).expect("convert");

    let first = seen.first().expect("at least one progress report");
    assert_eq!(
        first.rows, 0,
        "the first report comes from the scan that precedes decoding"
    );
    assert!(
        first.bytes_read.is_some_and(|bytes| bytes > 0),
        "the discovery report carries the bytes examined so far: {first:?}"
    );
    assert!(
        seen.last().expect("a final report").rows > 0,
        "decoding still reports its own rows"
    );
}

#[test]
fn verify_output_checks_counts_and_says_so() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "verify.jsonl", FIDELITY_JSONL);
    let output = dir.path().join("verify.json");
    let report = convert(&input, &output, &to(OutputFormat::Json), |_| {}).expect("convert");

    verify_json(&input, &output, report.rows).expect("counts agree on an untouched output");

    let mut rows = converted_rows(&output);
    rows[0]["int"] = json!(-1);
    std::fs::write(&output, serde_json::to_vec(&rows).unwrap()).expect("rewrite one value");

    verify_json(&input, &output, report.rows)
        .expect("verify_output compares row and column counts, not values");
}

#[test]
fn verify_output_counts_the_columns_discovery_found_not_the_ones_sampling_would() {
    let dir = tempfile::tempdir().unwrap();
    let mut text = String::new();
    for index in 0..SAMPLE_ROWS {
        writeln!(text, r#"{{"a":{index}}}"#).unwrap();
    }
    writeln!(text, r#"{{"a":{SAMPLE_ROWS},"b":"late"}}"#).unwrap();
    let input = write_file(dir.path(), "late.jsonl", text);
    let output = dir.path().join("late.json");

    let report = convert(&input, &output, &to(OutputFormat::Json), |_| {}).expect("convert");
    verify_json(&input, &output, report.rows)
        .expect("the expected column count comes from the same complete schema the writer used");
}
