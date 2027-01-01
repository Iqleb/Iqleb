use super::CSV;
use crate::common::{core_fixture, inspect_json, run_on, stderr_of, stdout_of, write_file};
use rust_xlsxwriter::Workbook;
use serde_json::json;
use std::path::Path;

#[test]
fn inspect_json_carries_per_column_statistics_and_their_scope() {
    let dir = tempfile::tempdir().expect("tempdir");
    let input = write_file(dir.path(), "data.csv", "id,name\n1,Amina\n2,\n3,Amina\n");

    let value = inspect_json(&input);

    assert_eq!(value["statsScope"]["source"], "scan");
    assert_eq!(value["statsScope"]["rows"], 3);
    assert_eq!(value["statsScope"]["complete"], true);

    let id = &value["columns"][0]["stats"];
    assert_eq!(id["nullCount"], 0);
    assert_eq!(id["min"], "1");
    assert_eq!(id["max"], "3");
    assert_eq!(id["distinct"], 3);
    assert_eq!(id["distinctExact"], true);

    let name = &value["columns"][1]["stats"];
    assert_eq!(name["nullCount"], 1);
    assert_eq!(name["distinct"], 1, "one non-null value, repeated");
}

#[test]
fn the_human_table_shows_the_statistics_and_says_what_they_cover() {
    let dir = tempfile::tempdir().expect("tempdir");
    let input = write_file(dir.path(), "data.csv", CSV);

    let output = run_on(&["inspect"], &input);

    assert!(output.status.success());
    let stdout = stdout_of(&output);
    for needle in ["nulls", "distinct", "min", "max", "all 2 rows scanned"] {
        assert!(stdout.contains(needle), "missing {needle:?} in: {stdout}");
    }
}

#[test]
fn inspect_json_orders_decimal_extremes_by_value() {
    let fixture = core_fixture("decimal-order/prices.parquet");

    let value = inspect_json(&fixture);
    let stats = &value["columns"][0]["stats"];
    assert_eq!(value["columns"][0]["name"], "price");
    assert_eq!(stats["min"], "5.00");
    assert_eq!(stats["max"], "20.00");
}

fn nested_null_counts(dir: &Path, name: &str) -> (serde_json::Value, Vec<serde_json::Value>) {
    let value = inspect_json(dir.join(name));
    let counts = value["columns"]
        .as_array()
        .expect("columns")
        .iter()
        .map(|column| column["stats"]["nullCount"].clone())
        .collect();
    (value["statsScope"]["source"].clone(), counts)
}

#[test]
fn inspect_json_null_count_of_a_nested_column_depends_on_where_the_stats_come_from() {
    let dir = tempfile::tempdir().expect("tempdir");
    write_file(
        dir.path(),
        "nested.jsonl",
        "{\"i\":1,\"l\":[1],\"s\":{\"a\":1}}\n{\"i\":null,\"l\":null,\"s\":null}\n{\"i\":3,\"l\":[],\"s\":{\"a\":null}}\n",
    );
    for target in ["parquet", "arrow"] {
        let output = run_on(
            &["convert", "--to", target],
            dir.path().join("nested.jsonl"),
        );
        assert!(output.status.success(), "stderr: {}", stderr_of(&output));
    }

    let (source, counts) = nested_null_counts(dir.path(), "nested.parquet");
    assert_eq!(source, "metadata");
    assert_eq!(counts, [json!(1), json!(null), json!(null)]);

    let output = run_on(&["inspect"], dir.path().join("nested.parquet"));
    let text = stdout_of(&output);
    let nulls_of = |name: &str| {
        let line = text
            .lines()
            .find(|line| line.trim_start().starts_with(name));
        line.expect("column row")
            .split_whitespace()
            .nth(2)
            .map(str::to_owned)
    };
    assert_eq!(nulls_of("i "), Some("1".to_owned()));
    assert_eq!(nulls_of("l "), Some("—".to_owned()));

    let (source, counts) = nested_null_counts(dir.path(), "nested.arrow");
    assert_eq!(source, "scan");
    assert_eq!(counts, [json!(1), json!(1), json!(1)]);
}

#[test]
fn inspect_of_a_tall_workbook_does_not_claim_a_partial_read() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut workbook = Workbook::new();
    let sheet = workbook.add_worksheet();
    sheet.write_string(0, 0, "id").unwrap();
    for row in 1..=9_000u32 {
        sheet.write_number(row, 0, f64::from(row)).unwrap();
    }
    let input = dir.path().join("tall.xlsx");
    workbook.save(&input).unwrap();

    let output = run_on(&["inspect"], &input);
    assert!(output.status.success(), "stderr: {}", stderr_of(&output));
    let text = stdout_of(&output);
    assert!(text.contains("rows:    9,000"), "{text}");
    assert!(
        text.contains(
            "first 8,192 rows scanned (column types and the row count come from reading the whole sheet)"
        ),
        "{text}"
    );
    assert!(!text.contains("reads only the start"), "{text}");
}
