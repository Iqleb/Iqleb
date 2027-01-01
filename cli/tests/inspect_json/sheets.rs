use super::CSV;
use crate::common::{inspect_json, iqleb, run_on, stderr_of, stdout_of, write_file};
use rust_xlsxwriter::Workbook;
use std::path::{Path, PathBuf};

fn build_two_sheet_workbook(dir: &Path) -> PathBuf {
    let path = dir.join("book.xlsx");
    let mut workbook = Workbook::new();

    let people = workbook.add_worksheet().set_name("people").unwrap();
    people.write_string(0, 0, "id").unwrap();
    people.write_string(0, 1, "name").unwrap();
    for row in 0..3u32 {
        people.write_number(row + 1, 0, (row + 1) as f64).unwrap();
        people.write_string(row + 1, 1, format!("p{row}")).unwrap();
    }

    let notes = workbook.add_worksheet().set_name("notes").unwrap();
    notes.write_string(0, 0, "note").unwrap();
    notes.write_string(1, 0, "hello").unwrap();

    workbook.save(&path).unwrap();
    path
}

#[test]
fn inspect_json_on_a_workbook_lists_every_sheet_and_reads_the_one_asked_for() {
    let dir = tempfile::tempdir().expect("tempdir");
    let book = build_two_sheet_workbook(dir.path());

    let output = run_on(&["inspect", "--json", "--sheet", "notes"], &book);

    assert!(output.status.success(), "stderr: {}", stderr_of(&output));
    let value: serde_json::Value =
        serde_json::from_slice(&output.stdout).expect("stdout should be valid JSON");

    let sheets: Vec<&str> = value["sheetNames"]
        .as_array()
        .expect("sheetNames array")
        .iter()
        .map(|s| s.as_str().unwrap())
        .collect();
    assert_eq!(sheets, ["people", "notes"]);

    let columns = value["columns"].as_array().expect("columns array");
    assert_eq!(columns.len(), 1);
    assert_eq!(columns[0]["name"], "note");
    assert_eq!(value["rowCount"], 1);
    assert_eq!(columns[0]["stats"]["min"], "hello");
}

#[test]
fn inspect_json_on_a_workbook_defaults_to_the_first_sheet() {
    let dir = tempfile::tempdir().expect("tempdir");
    let book = build_two_sheet_workbook(dir.path());

    let value = inspect_json(&book);
    assert_eq!(value["sheetNames"].as_array().unwrap().len(), 2);
    assert_eq!(value["columns"][0]["name"], "id");
    assert_eq!(value["rowCount"], 3);
}

fn inspected_sheet_of(args: &[&str], book: &Path) -> serde_json::Value {
    let output = iqleb()
        .args(["inspect", "--json"])
        .args(args)
        .arg(book)
        .output()
        .expect("run iqleb");
    assert!(output.status.success(), "stderr: {}", stderr_of(&output));
    let value: serde_json::Value =
        serde_json::from_slice(&output.stdout).expect("stdout should be valid JSON");
    value["inspectedSheet"].clone()
}

#[test]
fn inspect_json_names_the_sheet_chosen_by_name_index_or_default() {
    let dir = tempfile::tempdir().expect("tempdir");
    let book = build_two_sheet_workbook(dir.path());

    assert_eq!(inspected_sheet_of(&["--sheet", "notes"], &book), "notes");
    assert_eq!(inspected_sheet_of(&["--sheet", "1"], &book), "notes");
    assert_eq!(inspected_sheet_of(&["--sheet", "0"], &book), "people");
    assert_eq!(inspected_sheet_of(&[], &book), "people");
}

#[test]
fn inspect_text_names_the_sheet_it_inspected() {
    let dir = tempfile::tempdir().expect("tempdir");
    let book = build_two_sheet_workbook(dir.path());

    for (args, expected) in [
        (vec!["--sheet", "notes"], "notes"),
        (vec!["--sheet", "1"], "notes"),
        (vec![], "people"),
    ] {
        let output = iqleb()
            .arg("inspect")
            .args(&args)
            .arg(&book)
            .output()
            .expect("run iqleb");
        assert!(output.status.success(), "stderr: {}", stderr_of(&output));
        let stdout = stdout_of(&output);
        assert!(
            stdout
                .lines()
                .any(|line| line == format!("sheet:   {expected}")),
            "{args:?}: {stdout}"
        );
    }
}

#[test]
fn inspect_json_has_no_inspected_sheet_for_an_input_without_sheets() {
    let dir = tempfile::tempdir().expect("tempdir");
    let input = write_file(dir.path(), "data.csv", CSV);

    let value = inspect_json(&input);
    assert!(value["inspectedSheet"].is_null(), "{value}");
}
