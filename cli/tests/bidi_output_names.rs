use crate::common::{outputs_named, run_on, stderr_of, stdout_of};
use rusqlite::Connection;
use rust_xlsxwriter::Workbook;
use std::path::{Path, PathBuf};

pub(crate) const CONTROLS: [char; 12] = [
    '\u{202A}', '\u{202B}', '\u{202C}', '\u{202D}', '\u{202E}', '\u{2066}', '\u{2067}', '\u{2068}',
    '\u{2069}', '\u{200E}', '\u{200F}', '\u{061C}',
];

pub(crate) fn build_database(dir: &Path, tables: &[&str]) -> PathBuf {
    let path = dir.join("d.sqlite");
    let conn = Connection::open(&path).expect("create database");
    for table in tables {
        conn.execute_batch(&format!(
            "CREATE TABLE \"{table}\" (a INTEGER); INSERT INTO \"{table}\" VALUES (1);"
        ))
        .expect("populate database");
    }
    conn.close().expect("close database");
    path
}

fn build_workbook(dir: &Path, sheets: &[&str]) -> PathBuf {
    let path = dir.join("b.xlsx");
    let mut workbook = Workbook::new();
    for name in sheets {
        let sheet = workbook.add_worksheet().set_name(*name).unwrap();
        sheet.write_number(0, 0, 1.0).unwrap();
    }
    workbook.save(&path).unwrap();
    path
}

fn fan_out(input: &Path, selector: &str) -> std::process::Output {
    let output = run_on(
        &["convert", selector, "all", "--to", "csv", "--overwrite"],
        input,
    );
    assert!(output.status.success(), "{}", stderr_of(&output));
    output
}

#[test]
fn a_bidi_control_in_a_table_name_is_replaced_in_the_output_name() {
    let dir = tempfile::tempdir().unwrap();
    let db = build_database(dir.path(), &["invoice\u{202E}fdp.exe"]);
    let output = fan_out(&db, "--table");
    assert_eq!(outputs_named(dir.path(), "csv"), ["d-invoice_fdp.exe.csv"]);
    assert!(stdout_of(&output).contains("d-invoice_fdp.exe.csv"));
}

#[test]
fn a_bidi_control_in_a_sheet_name_is_replaced_in_the_output_name() {
    let dir = tempfile::tempdir().unwrap();
    let book = build_workbook(dir.path(), &["invoice\u{202E}fdp.exe"]);
    let output = fan_out(&book, "--sheet");
    assert_eq!(outputs_named(dir.path(), "csv"), ["b-invoice_fdp.exe.csv"]);
    assert!(stdout_of(&output).contains("b-invoice_fdp.exe.csv"));
}

#[test]
fn every_listed_bidi_control_is_replaced() {
    let dir = tempfile::tempdir().unwrap();
    for control in CONTROLS {
        let book = build_workbook(dir.path(), &[&format!("x{control}y")]);
        fan_out(&book, "--sheet");
        assert_eq!(
            outputs_named(dir.path(), "csv"),
            ["b-x_y.csv"],
            "U+{:04X}",
            control as u32
        );
        std::fs::remove_file(dir.path().join("b-x_y.csv")).unwrap();
    }
}

#[test]
fn visible_right_to_left_and_joiner_text_is_untouched() {
    let names = [
        "فاتورة",
        "חשבונית",
        "abc שלום def",
        "👨\u{200D}👩\u{200D}👧",
        "می\u{200C}خواهم",
        "e\u{0301}",
        "日本語",
    ];
    let dir = tempfile::tempdir().unwrap();
    let db = build_database(dir.path(), &names);
    fan_out(&db, "--table");
    let mut expected: Vec<String> = names.iter().map(|name| format!("d-{name}.csv")).collect();
    expected.sort();
    assert_eq!(outputs_named(dir.path(), "csv"), expected);
}

#[test]
fn names_differing_only_in_a_bidi_control_are_refused_instead_of_overwriting() {
    let dir = tempfile::tempdir().unwrap();
    let db = build_database(dir.path(), &["a\u{202E}b", "a_b"]);
    let output = run_on(&["convert", "--table", "all", "--to", "csv"], &db);
    assert!(!output.status.success());
    assert!(stderr_of(&output).contains("would both write"));
    assert!(outputs_named(dir.path(), "csv").is_empty());
}
