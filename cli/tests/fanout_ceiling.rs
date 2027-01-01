use crate::common::{iqleb, listing as entries, stderr_of, stdout_of};
use crate::fanout_byte_ceiling::gif_of;
use rust_xlsxwriter::Workbook;
use std::path::{Path, PathBuf};
use std::process::Output;

const CEILING: &str = "3";

fn workbook(dir: &Path, sheets: usize) -> PathBuf {
    let path = dir.join("book.xlsx");
    let mut workbook = Workbook::new();
    for index in 0..sheets {
        let sheet = workbook
            .add_worksheet()
            .set_name(format!("s{index}"))
            .unwrap();
        sheet.write_number(0, 0, index as f64).unwrap();
    }
    workbook.save(&path).unwrap();
    path
}

fn database(dir: &Path, tables: usize) -> PathBuf {
    let path = dir.join("db.sqlite");
    let connection = rusqlite::Connection::open(&path).unwrap();
    for index in 0..tables {
        connection
            .execute_batch(&format!(
                "CREATE TABLE t{index}(a); INSERT INTO t{index} VALUES ({index});"
            ))
            .unwrap();
    }
    path
}

fn fan_out(input: &Path, selector: &[&str], to: &str, extra: &[&str]) -> Output {
    iqleb()
        .env("IQLEB_FANOUT_TEST_MAX_OUTPUTS", CEILING)
        .args(["convert", "--to", to, "--overwrite"])
        .args(selector)
        .args(extra)
        .arg(input)
        .output()
        .unwrap()
}

fn assert_refused(output: &Output, count: &str, single: &str) {
    assert_eq!(output.status.code(), Some(1), "{}", stderr_of(output));
    let message = stderr_of(output);
    assert!(message.contains(count), "{message}");
    assert!(message.contains("more than the 3 outputs"), "{message}");
    assert!(message.contains(single), "{message}");
    assert_eq!(stdout_of(output), "");
}

#[test]
fn a_fan_out_above_the_ceiling_is_refused_before_any_file_is_written() {
    type Build = fn(&Path) -> PathBuf;
    let cases: [(Build, &str, &str, &str); 3] = [
        (|dir| gif_of(dir, "a.gif", 4), "--page", "png", "4 frames"),
        (|dir| workbook(dir, 4), "--sheet", "csv", "4 sheets"),
        (|dir| database(dir, 4), "--table", "csv", "4 tables"),
    ];
    for (build, flag, to, count) in cases {
        let dir = tempfile::tempdir().unwrap();
        let input = build(dir.path());
        let output = fan_out(&input, &[flag, "all"], to, &[]);
        assert_refused(&output, count, &format!("{flag} N"));
        assert_eq!(entries(dir.path()).len(), 1, "{flag}");
        assert!(input.exists(), "{flag}");
    }
}

#[test]
fn frames_at_the_ceiling_still_convert() {
    let dir = tempfile::tempdir().unwrap();
    let input = gif_of(dir.path(), "a.gif", 3);
    let output = fan_out(&input, &["--page", "all"], "png", &[]);
    assert!(output.status.success(), "{}", stderr_of(&output));
    assert_eq!(
        entries(dir.path()),
        ["a-1.png", "a-2.png", "a-3.png", "a.gif"]
    );
}

#[test]
fn sheets_at_the_ceiling_still_convert() {
    let dir = tempfile::tempdir().unwrap();
    let input = workbook(dir.path(), 3);
    let output = fan_out(&input, &["--sheet", "all"], "csv", &[]);
    assert!(output.status.success(), "{}", stderr_of(&output));
    assert_eq!(
        entries(dir.path()),
        ["book-s0.csv", "book-s1.csv", "book-s2.csv", "book.xlsx"]
    );
}

#[test]
fn a_refused_fan_out_creates_no_output_directory() {
    let dir = tempfile::tempdir().unwrap();
    let input = workbook(dir.path(), 4);
    let out = dir.path().join("out");
    let output = fan_out(
        &input,
        &["--sheet", "all"],
        "csv",
        &["--output-dir", out.to_str().unwrap()],
    );
    assert_refused(&output, "4 sheets", "--sheet N");
    assert!(!out.exists());
}

#[test]
fn the_ceiling_applies_to_each_input_of_a_batch() {
    let dir = tempfile::tempdir().unwrap();
    let small = dir.path().join("small");
    let large = dir.path().join("large");
    std::fs::create_dir_all(&small).unwrap();
    std::fs::create_dir_all(&large).unwrap();
    let small_book = workbook(&small, 3);
    let large_book = workbook(&large, 4);
    let output = iqleb()
        .env("IQLEB_FANOUT_TEST_MAX_OUTPUTS", CEILING)
        .args(["convert", "--to", "csv", "--sheet", "all", "--overwrite"])
        .args([&small_book, &large_book])
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(
        stderr_of(&output).contains("4 sheets"),
        "{}",
        stderr_of(&output)
    );
    assert_eq!(entries(&small).len(), 4);
    assert_eq!(entries(&large), ["book.xlsx"]);
}
