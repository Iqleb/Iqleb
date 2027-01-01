use crate::common;
use crate::images_support::tiff_fixtures;

use common::{convert_in as run, stderr_of, stdout_of, write_file};
use rusqlite::Connection;
use rust_xlsxwriter::Workbook;
use std::path::Path;

const DUPLICATE: &str = "Column 'x' appears twice — fix the header row and try again.";

fn workbook(dir: &Path, sheets: &[(&str, bool)]) {
    workbook_named(dir, "book.xlsx", sheets);
}

fn workbook_named(dir: &Path, file: &str, sheets: &[(&str, bool)]) {
    let mut workbook = Workbook::new();
    for (name, duplicate) in sheets {
        let sheet = workbook.add_worksheet().set_name(*name).unwrap();
        sheet.write_string(0, 0, "x").unwrap();
        sheet
            .write_string(0, 1, if *duplicate { "x" } else { "y" })
            .unwrap();
        sheet.write_number(1, 0, 1.0).unwrap();
        sheet.write_number(1, 1, 2.0).unwrap();
    }
    workbook.save(dir.join(file)).unwrap();
}

#[test]
fn a_failed_sheet_names_its_output_whatever_the_job_count() {
    let dir = tempfile::tempdir().unwrap();
    workbook(
        dir.path(),
        &[("Good1", false), ("Dup", true), ("Good2", false)],
    );
    for jobs in ["1", "4"] {
        let output = run(
            dir.path(),
            &["book.xlsx", "--sheet", "all", "--jobs", jobs, "--overwrite"],
        );
        assert_eq!(output.status.code(), Some(1));
        assert_eq!(
            stdout_of(&output).replace(", replaced the existing file", ""),
            "book.xlsx → book-Good1.parquet (1 row)\nbook.xlsx → book-Good2.parquet (1 row)\n"
        );
        assert_eq!(
            stderr_of(&output),
            format!("book.xlsx → book-Dup.parquet: {DUPLICATE}\n1 of 3 conversions failed.\n")
        );
    }
}

#[test]
fn awkward_sheet_names_cannot_forge_or_break_failure_lines() {
    let dir = tempfile::tempdir().unwrap();
    let names = [
        "has space",
        "it's",
        "line\nbreak",
        "\u{202E}evil",
        "a-sheet-name-of-31-characters-xx",
    ];
    let names: Vec<&str> = names
        .iter()
        .map(|name| &name[..name.len().min(31)])
        .collect();
    let sheets: Vec<(&str, bool)> = names.iter().map(|name| (*name, true)).collect();
    workbook(dir.path(), &sheets);
    for jobs in ["1", "4"] {
        let output = run(
            dir.path(),
            &["book.xlsx", "--sheet", "all", "--jobs", jobs, "--overwrite"],
        );
        let stderr = stderr_of(&output);
        assert!(!stderr.contains('\u{202E}'), "{stderr}");
        let lines: Vec<&str> = stderr.lines().collect();
        assert_eq!(lines.len(), names.len() + 1, "{stderr}");
        for (line, _) in lines.iter().zip(&names) {
            assert!(line.starts_with("book.xlsx → book-"), "{line}");
            assert!(line.ends_with(&format!(": {DUPLICATE}")), "{line}");
        }
        assert_eq!(lines[names.len()], "5 of 5 conversions failed.");
    }
}

#[test]
fn a_failed_table_names_its_output_and_keeps_its_reason() {
    let dir = tempfile::tempdir().unwrap();
    let connection = Connection::open(dir.path().join("db.sqlite")).unwrap();
    connection
        .execute_batch("create table good(a); insert into good values (1); create table big(a);")
        .unwrap();
    connection
        .execute("insert into big values (?1)", [&"x".repeat(33_000)])
        .unwrap();
    drop(connection);
    for jobs in ["1", "4"] {
        let output = run(
            dir.path(),
            &[
                "db.sqlite",
                "--table",
                "all",
                "--to",
                "xlsx",
                "--jobs",
                jobs,
                "--overwrite",
            ],
        );
        assert_eq!(
            stdout_of(&output).replace(", replaced the existing file", ""),
            "db.sqlite → db-good.xlsx (1 row)\n"
        );
        assert_eq!(
            stderr_of(&output),
            "db.sqlite → db-big.xlsx: Excel format supports up to 32,767 characters in a cell; column 'a' of 'db.sqlite' holds 33,000 characters in record 1. Shorten the value or convert to CSV, JSONL, or Parquet instead.\n1 of 2 conversions failed.\n"
        );
    }
}

#[test]
fn a_hostile_input_name_inside_a_reason_is_escaped() {
    let dir = tempfile::tempdir().unwrap();
    let (file, escaped) = if cfg!(unix) {
        ("a\nb\u{202E}.sqlite", "a\\nb\\u{202E}.sqlite")
    } else {
        ("a\u{202E}b.sqlite", "a\\u{202E}b.sqlite")
    };
    let connection = Connection::open(dir.path().join(file)).unwrap();
    connection.execute_batch("create table big(a)").unwrap();
    connection
        .execute("insert into big values (?1)", [&"x".repeat(33_000)])
        .unwrap();
    drop(connection);
    let output = run(dir.path(), &[file, "--table", "all", "--to", "xlsx"]);
    let stderr = stderr_of(&output);
    let stem = escaped.trim_end_matches(".sqlite");
    let expected = format!(
        "{escaped} → {stem}-big.xlsx: Excel format supports up to 32,767 characters in a cell; column 'a' of '{escaped}' holds 33,000 characters in record 1. Shorten the value or convert to CSV, JSONL, or Parquet instead.\n1 of 1 conversions failed.\n"
    );
    assert_eq!(stderr, expected);
}

#[test]
fn a_failed_page_drops_the_repeated_failed_while_reading_prefix() {
    let dir = tempfile::tempdir().unwrap();
    write_file(
        dir.path(),
        "pages.tiff",
        tiff_fixtures::truncated_later_ifd_tiff(),
    );
    for jobs in ["1", "4"] {
        let output = run(
            dir.path(),
            &[
                "pages.tiff",
                "--page",
                "all",
                "--to",
                "png",
                "--jobs",
                jobs,
                "--overwrite",
            ],
        );
        assert_eq!(output.status.code(), Some(1));
        let stderr = stderr_of(&output);
        let line = stderr.lines().next().unwrap();
        assert!(
            line.starts_with("pages.tiff → pages-2.png: page 2 uses a TIFF variant"),
            "{stderr}"
        );
        assert!(!stderr.contains("Failed while reading"), "{stderr}");
    }
}

#[test]
fn a_hostile_input_name_is_escaped_in_every_failure_line() {
    let dir = tempfile::tempdir().unwrap();
    let file = if cfg!(unix) {
        "a\nb\u{202E}.xlsx"
    } else {
        "a\u{202E}b.xlsx"
    };
    workbook_named(dir.path(), file, &[("One", true), ("Two", true)]);
    let output = run(dir.path(), &[file, "--sheet", "all"]);
    let stderr = stderr_of(&output);
    let escaped = if cfg!(unix) {
        "a\\nb\\u{202E}.xlsx"
    } else {
        "a\\u{202E}b.xlsx"
    };
    let lines: Vec<&str> = stderr.lines().collect();
    assert_eq!(lines.len(), 3, "{stderr}");
    for (line, sheet) in lines.iter().zip(["One", "Two"]) {
        let stem = escaped.trim_end_matches(".xlsx");
        assert_eq!(
            *line,
            format!("{escaped} → {stem}-{sheet}.parquet: {DUPLICATE}")
        );
    }
}

#[test]
fn single_sheets_and_plain_batches_keep_their_wording() {
    let dir = tempfile::tempdir().unwrap();
    workbook(dir.path(), &[("Good1", false), ("Dup", true)]);
    let single = run(dir.path(), &["book.xlsx", "--sheet", "Dup"]);
    assert_eq!(stderr_of(&single), format!("{DUPLICATE}\n"));
    write_file(dir.path(), "ok.csv", "a,b\n1,2\n");
    write_file(dir.path(), "bad.csv", "a,a\n1,2\n");
    let batch = run(dir.path(), &["ok.csv", "bad.csv"]);
    assert_eq!(
        stderr_of(&batch),
        "bad.csv: Column 'a' appears twice — fix the header row and try again.\n1 of 2 conversions failed.\n"
    );
}

#[test]
fn json_failures_are_unchanged() {
    let dir = tempfile::tempdir().unwrap();
    workbook(dir.path(), &[("Good1", false), ("Dup", true)]);
    let output = run(dir.path(), &["book.xlsx", "--sheet", "all", "--json"]);
    let json: serde_json::Value = serde_json::from_str(&stdout_of(&output)).unwrap();
    let failed = &json["results"][1];
    assert_eq!(failed["output"], "book-Dup.parquet");
    assert_eq!(failed["error"], DUPLICATE);
}
