use crate::common::{core_fixture, iqleb, stderr_of};
use std::path::{Path, PathBuf};

fn fixture(name: &str) -> PathBuf {
    core_fixture("non-cell-sheets").join(name)
}

fn sheet_all(book: &Path, json: bool) -> std::process::Output {
    let dir = tempfile::tempdir().unwrap();
    let mut command = iqleb();
    command.args(["convert", "--sheet", "all", "--to", "csv", "--output-dir"]);
    command.arg(dir.path());
    if json {
        command.arg("--json");
    }
    let output = command.arg(book).output().unwrap();
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
    output
}

fn refusal(name: &str) -> String {
    let output = sheet_all(&fixture(name), false);
    assert_eq!(output.status.code(), Some(1), "{name}");
    let stderr = stderr_of(&output);
    let mut lines = stderr.lines();
    let message = lines.next().unwrap().to_string();
    assert_eq!(lines.next(), Some("1 of 1 conversions failed."), "{name}");
    assert_eq!(lines.next(), None, "{name}");
    message
}

#[test]
fn a_workbook_without_cell_sheets_names_every_sheet_by_kind() {
    for (name, sheets) in [
        ("chart_only.xlsx", "1 chart sheet (Chart1)"),
        ("dialog_only.xlsx", "1 dialog sheet (Dialog1)"),
        ("macro_only.xlsx", "1 macro sheet (Macro1)"),
        (
            "mixed.xlsx",
            "2 chart sheets (Chart1, Chart2), 1 dialog sheet (Dialog1), 1 macro sheet (Macro1)",
        ),
    ] {
        let expected = format!(
            "'{}' contains no data to convert — it has no sheet that holds cells: {sheets}.",
            fixture(name).display()
        );
        assert_eq!(refusal(name), expected);
    }
}

#[test]
fn json_keeps_the_failure_with_the_empty_input_kind() {
    let output = sheet_all(&fixture("chart_only.xlsx"), true);
    assert_eq!(output.status.code(), Some(1));
    let value: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let entry = &value["results"][0];
    assert_eq!(entry["status"], "failed");
    assert_eq!(entry["errorKind"], "empty-input");
    assert_eq!(
        entry["error"],
        format!(
            "'{}' contains no data to convert — it has no sheet that holds cells: 1 chart sheet (Chart1).",
            fixture("chart_only.xlsx").display()
        )
    );
}

#[test]
fn thousands_of_chart_sheets_list_three_names_and_a_count() {
    let message = refusal("many_charts.xlsx");
    assert!(
        message.ends_with("4000 chart sheets (C0, C1, C2 and 3997 more)."),
        "{message}"
    );
    assert!(message.len() < 400, "{}", message.len());
}

#[test]
fn a_long_sheet_name_is_shortened_and_its_bidi_control_escaped() {
    let message = refusal("long_name.xlsx");
    let name = format!("{}\\u{{202E}}{}…", "L".repeat(10), "M".repeat(53));
    assert!(
        message.ends_with(&format!("1 chart sheet ({name}).")),
        "{message}"
    );
}

#[test]
fn a_workbook_with_no_sheets_still_says_it_has_no_sheets() {
    let message = refusal("no_sheets.xlsx");
    assert_eq!(
        message,
        format!("'{}' has no sheets.", fixture("no_sheets.xlsx").display())
    );
}
