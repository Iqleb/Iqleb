use crate::common::{iqleb, run_between, run_with_stdin, stderr_of, stdout_of};
use rust_xlsxwriter::Workbook;
use std::path::{Path, PathBuf};

fn workbook(dir: &Path, second: &str) -> PathBuf {
    let path = dir.join("book.xlsx");
    let mut book = Workbook::new();
    let summary = book.add_worksheet().set_name("Summary").unwrap();
    summary.write_string(0, 0, "a").unwrap();
    summary.write_number(1, 0, 1.0).unwrap();
    let named = book.add_worksheet().set_name(second).unwrap();
    named.write_string(0, 0, "x").unwrap();
    named.write_string(0, 1, "y").unwrap();
    named.write_number(1, 0, 1.0).unwrap();
    named.write_number(1, 1, 2.0).unwrap();
    book.save(&path).unwrap();
    path
}

fn database(dir: &Path, table: &str) -> PathBuf {
    let path = dir.join("d.sqlite");
    let conn = rusqlite::Connection::open(&path).unwrap();
    conn.execute_batch(&format!(
        "CREATE TABLE Summary (a INTEGER); INSERT INTO Summary VALUES (1); CREATE TABLE \"{table}\" (x INTEGER, y INTEGER); INSERT INTO \"{table}\" VALUES (1, 2);"
    ))
    .unwrap();
    conn.close().unwrap();
    path
}

fn piped(path: &Path, from: &str, flag: &str, selector: &str) -> std::process::Output {
    run_with_stdin(
        &[
            "convert", "-", "--from", from, "--to", "csv", "-o", "-", flag, selector,
        ],
        std::fs::read(path).unwrap(),
    )
}

#[test]
fn sheet_named_all_is_selected_from_standard_input_in_any_spelling() {
    let dir = tempfile::tempdir().unwrap();
    let book = workbook(dir.path(), "All");
    for selector in ["All", "1"] {
        let output = piped(&book, "xlsx", "--sheet", selector);
        assert_eq!(output.status.code(), Some(0), "{}", stderr_of(&output));
        assert_eq!(stdout_of(&output), "x,y\n1,2\n");
    }
    let output = piped(&book, "xlsx", "--sheet", "Summary");
    assert_eq!(stdout_of(&output), "a\n1\n");
}

#[test]
fn table_named_all_is_selected_from_standard_input() {
    let dir = tempfile::tempdir().unwrap();
    let db = database(dir.path(), "All");
    let output = piped(&db, "sqlite", "--table", "All");
    assert_eq!(output.status.code(), Some(0), "{}", stderr_of(&output));
    assert_eq!(stdout_of(&output), "x,y\n1,2\n");
}

#[test]
fn all_spelling_without_such_sheet_names_what_was_typed_and_the_sheets() {
    let dir = tempfile::tempdir().unwrap();
    let book = workbook(dir.path(), "Other");
    let output = piped(&book, "xlsx", "--sheet", "All");
    assert_eq!(output.status.code(), Some(1));
    let error = stderr_of(&output);
    assert!(error.starts_with("'All' for --sheet"), "{error}");
    assert!(error.contains("select the sheet by index"), "{error}");
    assert!(error.contains("Summary, Other"), "{error}");
    assert!(output.stdout.is_empty());
}

#[test]
fn lowercase_all_from_standard_input_says_what_to_do() {
    let dir = tempfile::tempdir().unwrap();
    let book = workbook(dir.path(), "All");
    let output = piped(&book, "xlsx", "--sheet", "all");
    assert_eq!(output.status.code(), Some(1));
    let error = stderr_of(&output);
    assert!(
        error.starts_with(
            "'all' for --sheet, --table or --page can't be combined with stdin/stdout piping"
        ),
        "{error}"
    );
    assert!(
        error.contains("save the workbook to a file, or select the sheet by index."),
        "{error}"
    );
}

#[test]
fn path_forms_are_unchanged() {
    let dir = tempfile::tempdir().unwrap();
    let book = workbook(dir.path(), "All");
    for (selector, expected) in [
        ("All", "x,y\n1,2\n"),
        ("1", "x,y\n1,2\n"),
        ("Summary", "a\n1\n"),
    ] {
        let output = run_between(
            &["convert"],
            &book,
            &["--to", "csv", "-o", "-", "--sheet", selector],
        );
        assert_eq!(stdout_of(&output), expected);
    }
}

#[test]
fn path_to_standard_output_refusal_names_what_was_typed() {
    let dir = tempfile::tempdir().unwrap();
    let book = workbook(dir.path(), "Other");
    let output = run_between(
        &["convert"],
        &book,
        &["--to", "csv", "-o", "-", "--sheet", "ALL"],
    );
    assert_eq!(output.status.code(), Some(1));
    assert!(
        stderr_of(&output).starts_with("'ALL' for --sheet"),
        "{}",
        stderr_of(&output)
    );
}

const SELECTORS: [(&str, &str); 3] = [("--sheet", "all"), ("--table", "all"), ("--page", "all")];

#[test]
fn selector_all_on_single_table_input_gets_the_selector_refusal_on_stdin_and_stdout() {
    let dir = tempfile::tempdir().unwrap();
    let csv = dir.path().join("a.csv");
    std::fs::write(&csv, "a,b\n1,2\n").unwrap();
    for (flag, value) in SELECTORS {
        let from_stdin = run_with_stdin(
            &["convert", "-", "--from", "csv", "--to", "json", flag, value],
            std::fs::read(&csv).unwrap(),
        );
        let to_stdout = run_between(
            &["convert"],
            &csv,
            &["--to", "json", "-o", "-", flag, value],
        );
        let by_index = run_with_stdin(
            &["convert", "-", "--from", "csv", "--to", "json", flag, "1"],
            std::fs::read(&csv).unwrap(),
        );
        for output in [&from_stdin, &to_stdout] {
            let error = stderr_of(output);
            assert_eq!(output.status.code(), Some(1), "{flag}: {error}");
            assert!(
                error.contains("only applies to spreadsheet workbooks"),
                "{error}"
            );
            assert!(!error.contains("save the workbook"), "{error}");
        }
        assert_eq!(stderr_of(&from_stdin), stderr_of(&by_index));
        assert!(stderr_of(&from_stdin).starts_with("standard input is CSV"));
        assert!(stderr_of(&to_stdout).starts_with("'"));
    }
}

#[test]
fn selector_all_on_json_parquet_and_pdf_stdin_gets_the_selector_refusal() {
    for (from, expected) in [
        ("json", "only applies to spreadsheet workbooks"),
        ("parquet", "only applies to spreadsheet workbooks"),
        ("pdf", "has nothing to select"),
    ] {
        let output = run_with_stdin(
            &[
                "convert", "-", "--from", from, "--to", "csv", "--table", "all",
            ],
            b"x",
        );
        let error = stderr_of(&output);
        assert_eq!(output.status.code(), Some(1), "{from}: {error}");
        assert!(error.starts_with("standard input is "), "{error}");
        assert!(
            error.contains("a --sheet, --table or --page selector"),
            "{error}"
        );
        assert!(error.contains(expected), "{error}");
    }
}

#[test]
fn selector_all_on_inputs_with_several_parts_keeps_the_piping_refusal() {
    let dir = tempfile::tempdir().unwrap();
    let book = workbook(dir.path(), "Other");
    let db = database(dir.path(), "Other");
    for (path, from, flag) in [(&book, "xlsx", "--sheet"), (&db, "sqlite", "--table")] {
        let from_stdin = run_with_stdin(
            &["convert", "-", "--from", from, "--to", "csv", flag, "all"],
            std::fs::read(path).unwrap(),
        );
        let to_stdout = run_between(&["convert"], path, &["--to", "csv", "-o", "-", flag, "all"]);
        for output in [&from_stdin, &to_stdout] {
            let error = stderr_of(output);
            assert_eq!(output.status.code(), Some(1), "{error}");
            assert!(error.contains("save the workbook to a file"), "{error}");
        }
    }
}

#[test]
fn selector_all_with_several_inputs_to_standard_output_keeps_the_piping_refusal() {
    let dir = tempfile::tempdir().unwrap();
    let first = dir.path().join("a.csv");
    let second = dir.path().join("b.csv");
    std::fs::write(&first, "a\n1\n").unwrap();
    std::fs::write(&second, "a\n2\n").unwrap();
    let output = iqleb()
        .arg("convert")
        .args([&first, &second])
        .args(["--to", "json", "-o", "-", "--sheet", "all"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert!(
        stderr_of(&output).contains("save the workbook to a file"),
        "{}",
        stderr_of(&output)
    );
}
