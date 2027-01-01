use std::path::PathBuf;

use serde_json::{json, Value};

use iqleb_core::ConvertOptions;

use super::*;
use crate::commands::extras::ConvertExtras;

fn request(split: Value, column_types: Value, dialect: Value) -> SplitRequest {
    SplitRequest {
        sheet: None,
        dialect: serde_json::from_value(dialect).unwrap(),
        column_types: serde_json::from_value(column_types).unwrap(),
        split: serde_json::from_value(split).unwrap(),
    }
}

fn plan(input: &Path, split: Value) -> Result<SplitPlan, AppError> {
    planned(
        input,
        request(split, Value::Null, json!({})),
        &ConversionCancellation::new(),
        |_| {},
    )
}

fn table(dir: &Path, name: &str, text: &str) -> PathBuf {
    let path = dir.join(name);
    std::fs::write(&path, text).unwrap();
    path
}

const CITIES: &str = "city,n\nParis,1\nOslo,2\nParis,3\n";

#[test]
fn a_plan_has_the_shape_the_webview_reads() {
    let dir = tempfile::tempdir().unwrap();
    let input = table(dir.path(), "in.csv", CITIES);
    let plan = plan(&input, json!({ "by": "column", "column": "city" })).unwrap();
    assert_eq!(
        serde_json::to_value(plan).unwrap(),
        json!({
            "rows": 3,
            "values": 2,
            "sheetLimit": 200,
            "tooManySheets": false,
            "sheets": [
                { "name": "Paris", "rows": 2, "followOn": false },
                { "name": "Oslo", "rows": 1, "followOn": false },
            ],
        })
    );
}

#[test]
fn the_plan_equals_the_workbook_the_same_argument_writes() {
    let dir = tempfile::tempdir().unwrap();
    let input = table(dir.path(), "in.csv", CITIES);
    for split in [
        json!({ "by": "column", "column": "city" }),
        json!({ "by": "rows" }),
    ] {
        let planned = plan(&input, split.clone()).unwrap();
        let extras: ConvertExtras = serde_json::from_value(json!({ "split": split })).unwrap();
        let options = extras
            .apply(ConvertOptions {
                to: OutputFormat::Xlsx,
                ..Default::default()
            })
            .unwrap();
        let output = dir.path().join("out.xlsx");
        let report = iqleb_core::convert(&input, &output, &options, |_| {}).unwrap();
        let written: Vec<_> = report
            .sheets
            .into_iter()
            .map(|s| (s.name, s.rows))
            .collect();
        let expected: Vec<_> = planned
            .sheets
            .into_iter()
            .map(|s| (s.name, s.rows))
            .collect();
        assert_eq!(written, expected);
    }
}

#[test]
fn the_plan_reads_the_table_with_the_settings_of_the_conversion() {
    let dir = tempfile::tempdir().unwrap();
    let input = table(dir.path(), "in.csv", "code;n\n1.50;1\n1.5;2\n");
    let sheets = |column_types| {
        let split = json!({ "by": "column", "column": "code" });
        let request = request(split, column_types, json!({ "delimiter": ";" }));
        planned(&input, request, &ConversionCancellation::new(), |_| {})
            .unwrap()
            .sheets
            .len()
    };
    assert_eq!(sheets(json!([{ "name": "code", "readAs": "float64" }])), 1);
    assert_eq!(sheets(json!([{ "name": "code", "readAs": "text" }])), 2);
}

#[test]
fn the_tables_of_a_web_page_are_planned_under_the_name_of_the_page() {
    let dir = tempfile::tempdir().unwrap();
    let page = "<table><tr><th>city</th></tr><tr><td>Paris</td></tr></table>";
    let input = table(dir.path(), "page.html", page);
    let found = plan(&input, json!({ "by": "column", "column": "city" })).unwrap();
    assert_eq!(found.sheets[0].name, "Paris");
    let refused = plan(&input, json!({ "by": "column", "column": "town" })).unwrap_err();
    assert!(!refused.message.contains("html-tables"), "{refused:?}");
}

#[test]
fn a_missing_column_keeps_the_tag_the_window_words() {
    let dir = tempfile::tempdir().unwrap();
    let input = table(dir.path(), "in.csv", CITIES);
    let refused = plan(&input, json!({ "by": "column", "column": "town" })).unwrap_err();
    assert_eq!(refused.kind, "read-failed");
    assert_eq!(refused.fields["detailTag"], "split-column-not-found");
}

#[test]
fn a_folder_and_a_cancelled_plan_are_refused() {
    let dir = tempfile::tempdir().unwrap();
    let folder = plan(dir.path(), json!({ "by": "rows" })).unwrap_err();
    assert_eq!(folder.kind, "input-is-folder");
    let input = table(dir.path(), "in.csv", CITIES);
    let cancellation = ConversionCancellation::new();
    cancellation.cancel();
    let split = request(json!({ "by": "rows" }), Value::Null, json!({}));
    let stopped = planned(&input, split, &cancellation, |_| {}).unwrap_err();
    assert_eq!(stopped.kind, "cancelled");
}
