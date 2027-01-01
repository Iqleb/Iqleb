use crate::common;
use crate::split_by::assert_message;

use common::{convert_in as run, iqleb, stderr_of, stdout_of, write_file};
use std::fmt::Write;
use std::ops::Range;
use std::path::Path;
use std::process::Output;

const SHEET_ROWS: usize = 1_048_575;

fn numbers(rows: usize) -> String {
    numbers_in(0..rows)
}

fn numbers_in(rows: Range<usize>) -> String {
    let mut text = String::from("n\n");
    for row in rows {
        let _ = writeln!(text, "{row}");
    }
    text
}

fn read_sheet(book: &Path, number: usize) -> Output {
    let name = format!("Sheet{number}");
    let dir = book.parent().unwrap();
    let args = ["--sheet", &name, "--to", "csv", "-o", "-"];
    run(dir, &[&[book.to_str().unwrap()][..], &args].concat())
}

fn assert_split(book: &Path, rows: usize, sizes: &[usize]) {
    let mut start = 0;
    for (index, size) in sizes.iter().enumerate() {
        let sheet = read_sheet(book, index + 1);
        assert!(sheet.status.success(), "{}", stderr_of(&sheet));
        assert!(stdout_of(&sheet) == numbers_in(start..start + size));
        start += size;
    }
    assert_eq!(start, rows);
    assert!(!read_sheet(book, sizes.len() + 1).status.success());
}

#[test]
fn a_table_one_row_too_long_needs_the_option_and_then_fills_two_sheets() {
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "in.csv", numbers(SHEET_ROWS + 1));
    let out = write_file(dir.path(), "out.xlsx", "kept");

    let refused = run(dir.path(), &["in.csv", "-o", "out.xlsx", "--overwrite"]);
    assert_message(&refused, 1, "--split-rows");
    assert_eq!(std::fs::read(&out).unwrap(), b"kept");

    let split = run(
        dir.path(),
        &["in.csv", "-o", "out.xlsx", "--split-rows", "--overwrite"],
    );
    assert!(split.status.success(), "{}", stderr_of(&split));
    assert!(stdout_of(&split).contains("1,048,576 rows on 2 sheets"));
    assert_split(&out, SHEET_ROWS + 1, &[SHEET_ROWS, 1]);
}

#[test]
#[ignore = "writes millions of rows; run by hand"]
fn two_and_a_half_million_rows_fill_three_sheets() {
    for (rows, sizes) in [
        (SHEET_ROWS, vec![SHEET_ROWS]),
        (
            2_500_000,
            vec![SHEET_ROWS, SHEET_ROWS, 2_500_000 - 2 * SHEET_ROWS],
        ),
    ] {
        let dir = tempfile::tempdir().unwrap();
        write_file(dir.path(), "in.csv", numbers(rows));
        let split = run(dir.path(), &["in.csv", "--to", "xlsx", "--split-rows"]);
        assert!(split.status.success(), "{}", stderr_of(&split));
        assert_split(&dir.path().join("in.xlsx"), rows, &sizes);
    }
}

#[test]
fn json_lists_every_sheet() {
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "in.csv", numbers(5));
    let output = run(
        dir.path(),
        &["in.csv", "--to", "xlsx", "--split-rows=2", "--json"],
    );
    let summary: serde_json::Value = serde_json::from_str(&stdout_of(&output)).unwrap();
    assert_eq!(
        summary["results"][0]["sheets"],
        serde_json::json!([
            {"name": "Sheet1", "rows": 2},
            {"name": "Sheet2", "rows": 2},
            {"name": "Sheet3", "rows": 1},
        ])
    );

    let plain = run(
        dir.path(),
        &["in.csv", "--to", "xlsx", "--json", "--overwrite"],
    );
    let summary: serde_json::Value = serde_json::from_str(&stdout_of(&plain)).unwrap();
    assert!(summary["results"][0].get("sheets").is_none());
}

#[test]
fn a_batch_splits_each_input() {
    let dir = tempfile::tempdir().unwrap();
    for (name, rows) in [("a.csv", 3), ("b.csv", 4), ("c.csv", 1)] {
        write_file(dir.path(), name, numbers(rows));
    }
    let output = run(
        dir.path(),
        &["a.csv", "b.csv", "c.csv", "--to", "xlsx", "--split-rows=2"],
    );
    assert!(output.status.success(), "{}", stderr_of(&output));
    assert_split(&dir.path().join("a.xlsx"), 3, &[2, 1]);
    assert_split(&dir.path().join("b.xlsx"), 4, &[2, 2]);
    assert_split(&dir.path().join("c.xlsx"), 1, &[1]);
}

#[test]
fn standard_input_splits_into_sheets() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "in.csv", numbers(3));
    let output = iqleb()
        .current_dir(dir.path())
        .args(["convert", "-", "--from", "csv", "-o", "out.xlsx"])
        .arg("--split-rows=2")
        .stdin(std::fs::File::open(input).unwrap())
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", stderr_of(&output));
    assert_split(&dir.path().join("out.xlsx"), 3, &[2, 1]);
}

#[test]
fn other_targets_refuse_a_split() {
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "in.csv", numbers(3));
    for args in [
        &["in.csv", "--split-rows"][..],
        &["in.csv", "--to", "ods", "--split-rows"],
        &["in.csv", "-o", "out.parquet", "--split-rows=2"],
    ] {
        assert_message(&run(dir.path(), args), 1, "only applies to Excel output");
    }
    write_file(dir.path(), "in.pdf", "%PDF-1.4");
    for args in [
        &["in.pdf", "--to", "xlsx", "--split-rows"][..],
        &["-", "--from", "pdf", "-o", "out.xlsx", "--split-rows"],
    ] {
        assert_message(&run(dir.path(), args), 1, "does not apply to a PDF");
    }
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 2);
}

#[test]
fn all_and_a_split_are_refused() {
    let dir = tempfile::tempdir().unwrap();
    let database = dir.path().join("db.sqlite");
    rusqlite::Connection::open(database)
        .unwrap()
        .execute_batch("CREATE TABLE a(n); INSERT INTO a VALUES (0), (1), (2);")
        .unwrap();
    let args = ["db.sqlite", "--to", "xlsx", "--split-rows=2", "--table"];
    let all = run(dir.path(), &[&args[..], &["all"]].concat());
    assert_message(&all, 1, "can't be combined with 'all'");
    let one = run(dir.path(), &[&args[..], &["a"]].concat());
    assert!(one.status.success(), "{}", stderr_of(&one));
    assert_split(&dir.path().join("db.xlsx"), 3, &[2, 1]);
}

#[test]
fn option_conflicts_exit_before_reading() {
    let dir = tempfile::tempdir().unwrap();
    for (args, part) in [
        (&["x.csv", "--split-rows=0"][..], "from 1 to 1,048,575"),
        (&["x.csv", "--split-rows=1048576"], "from 1 to 1,048,575"),
        (&["x.csv", "--split-rows=-1"], "from 1 to 1,048,575"),
        (&["x.csv", "--split-rows=many"], "from 1 to 1,048,575"),
        (
            &["x.png", "--combine", "-o", "x.pdf", "--split-rows"],
            "cannot be used with",
        ),
    ] {
        assert_message(&run(dir.path(), args), 2, part);
    }
}
