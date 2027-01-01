use crate::common::{run_in, write_file};
use serde_json::Value;
use std::path::Path;

fn failure(dir: &Path, input: &str, to: &str) -> (String, Value) {
    let text = run_in(dir, &["convert", input, "--to", to]);
    assert_eq!(text.status.code(), Some(1));
    let json = run_in(dir, &["convert", input, "--to", to, "--json"]);
    let summary: Value = serde_json::from_slice(&json.stdout).expect("json summary");
    (
        String::from_utf8_lossy(&text.stderr).into_owned(),
        summary["results"][0]["errorFields"].clone(),
    )
}

fn check(input: &str, csv: &str, column: &str) {
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), input, csv);
    let (stderr, fields) = failure(dir.path(), input, "ods");
    assert!(
        stderr.contains("Failed while writing 'cell.ods'"),
        "{stderr}"
    );
    assert!(stderr.contains(&format!("column '{column}'")), "{stderr}");
    assert_eq!(fields["path"], "cell.ods");
    assert!(!dir.path().join("cell.ods").exists());
}

#[test]
fn a_control_character_in_a_cell_names_the_ods_target() {
    check("cell.csv", "a\n\"x\u{1}y\"\n", "a");
}

#[test]
fn a_control_character_in_a_header_names_the_ods_target() {
    check("cell.csv", "\"a\u{1}b\"\nx\n", "a\\u{1}b");
}

#[test]
fn xlsx_converts_the_same_data_without_error() {
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "cell.csv", "a\n\"x\u{1}y\"\n");
    let output = run_in(dir.path(), &["convert", "cell.csv", "--to", "xlsx"]);
    assert_eq!(output.status.code(), Some(0));
}
