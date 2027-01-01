use super::support::*;
use crate::common::{iqleb, run_on, run_on_two, stderr_of, write_file};
use std::path::Path;

fn only_inputs_remain(dir: &Path, expected: usize) {
    assert_eq!(std::fs::read_dir(dir).unwrap().count(), expected);
}

#[test]
fn non_delimited_inputs_are_refused_and_nothing_is_written() {
    let dir = tempfile::tempdir().unwrap();
    let json = write_file(dir.path(), "data.json", "[{\"id\":1}]");
    let csv = write_file(dir.path(), "data.csv", LEADING_ZEROS);
    let single = run_on(&["convert", "--column-type", "id=text"], &json);
    assert_eq!(single.status.code(), Some(1));
    assert!(
        stderr_of(&single).contains("only apply to delimited text"),
        "{}",
        stderr_of(&single)
    );
    assert!(!dir.path().join("data.parquet").exists());

    let batch = run_on_two(&["convert", "--column-type", "id=text"], &json, &csv);
    assert_eq!(batch.status.code(), Some(1));
    assert!(dir.path().join("data.parquet").exists());
    assert!(!dir.path().join("data.jsonl").exists());

    let inspected = run_on(&["inspect", "--column-type", "id=text"], &json);
    assert_eq!(inspected.status.code(), Some(1));
    assert!(stderr_of(&inspected).contains("only apply to delimited text"));
}

#[test]
fn invalid_declarations_exit_2_before_any_file_is_touched() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "data.csv", LEADING_ZEROS);
    let path = input.to_str().unwrap();
    for (flags, message) in [
        (vec!["--column-type", "=int64"], "must not be empty"),
        (
            vec!["--column-type", "id=blob"],
            "unknown column type 'blob'",
        ),
        (vec!["--column-type", "id"], "expected NAME=TYPE"),
        (vec!["--column-type", "id="], "unknown column type ''"),
        (
            vec!["--column-type", "id=text", "--column-type", "id=int64"],
            "more than once",
        ),
    ] {
        let output = iqleb()
            .arg("convert")
            .args(&flags)
            .arg(path)
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(2), "{flags:?}");
        assert!(
            stderr_of(&output).contains(message),
            "{flags:?}: {}",
            stderr_of(&output)
        );
        let inspected = iqleb()
            .arg("inspect")
            .args(&flags)
            .arg(path)
            .output()
            .unwrap();
        assert_eq!(inspected.status.code(), Some(2), "{flags:?}");
        let dry = iqleb()
            .args(["convert", "--dry-run"])
            .args(&flags)
            .arg(path)
            .output()
            .unwrap();
        assert_eq!(dry.status.code(), Some(2), "{flags:?}");
    }
    only_inputs_remain(dir.path(), 1);
}

#[test]
fn names_are_split_on_the_last_equals_sign() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "data.csv", "a=b,qty\n1,2\n");
    let output = run_on(&["convert", "--column-type", "a=b=text"], &input);
    assert!(output.status.success(), "{}", stderr_of(&output));
    assert_eq!(
        arrow_types(&dir.path().join("data.parquet")),
        ["Utf8", "Int64"]
    );
}

#[test]
fn fan_out_over_a_workbook_is_refused_not_ignored() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.xlsx");
    let mut workbook = rust_xlsxwriter::Workbook::new();
    let sheet = workbook.add_worksheet();
    sheet.write_string(0, 0, "id").unwrap();
    sheet.write_number(1, 0, 1.0).unwrap();
    workbook.save(&path).unwrap();
    let output = run_on(
        &["convert", "--sheet", "all", "--column-type", "id=text"],
        &path,
    );
    assert_eq!(output.status.code(), Some(1));
    assert!(
        stderr_of(&output).contains("only apply to delimited text"),
        "{}",
        stderr_of(&output)
    );
    assert!(!dir.path().join("book-Sheet1.parquet").exists());
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
}
