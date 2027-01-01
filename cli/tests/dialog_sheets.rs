use crate::common::{core_fixture, outputs_named, run_on, run_on_two, stderr_of, stdout_of};
use serde_json::json;
use std::path::PathBuf;

fn fixture(name: &str) -> PathBuf {
    core_fixture("dialog-sheets").join(name)
}

#[test]
fn sheet_all_converts_the_worksheet_and_leaves_the_dialog_sheet_out() {
    for name in ["dialog_first.xlsx", "dialog_last.xlsx"] {
        let dir = tempfile::tempdir().unwrap();
        let output = run_on_two(
            &["convert", "--sheet", "all", "--to", "csv", "--output-dir"],
            dir.path(),
            fixture(name),
        );
        assert!(output.status.success(), "{name}: {}", stderr_of(&output));
        let data = format!("{}-Data.csv", name.split('.').next().unwrap());
        assert_eq!(outputs_named(dir.path(), "csv"), [data.as_str()], "{name}");
        assert_eq!(
            std::fs::read_to_string(dir.path().join(data)).unwrap(),
            "h\n1\n",
            "{name}"
        );
    }
}

#[test]
fn list_sheets_marks_the_dialog_sheet_and_keeps_every_index() {
    let listing = run_on(
        &["inspect", "--list-sheets", "--json"],
        fixture("dialog_first.xlsx"),
    );
    assert!(listing.status.success(), "{}", stderr_of(&listing));
    let value: serde_json::Value = serde_json::from_slice(&listing.stdout).unwrap();
    assert_eq!(
        value["sheets"],
        json!([
            {"index": 0, "name": "Dialog1", "kind": "dialog"},
            {"index": 1, "name": "Data", "kind": "worksheet"},
        ])
    );
    assert_eq!(value["sheetNames"], json!(["Data"]));

    let listing = run_on(&["inspect", "--list-sheets"], fixture("dialog_first.xlsx"));
    let text = stdout_of(&listing);
    for line in ["  0      Dialog1  dialog", "  1      Data     worksheet"] {
        assert!(text.lines().any(|row| row == line), "{text}");
    }
}
