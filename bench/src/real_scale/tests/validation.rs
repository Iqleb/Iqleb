use std::fs;
use std::path::{Path, PathBuf};

use super::super::columnar::{self, Codec};
use super::super::{sqlite, text, validate, Expected, SEED};

const ROWS: u64 = 60;

struct Dir(PathBuf);

impl Dir {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("iqleb-valid-{}-{name}", std::process::id()));
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn check(format: &str, path: &Path, rows: u64, columns: u64) -> Result<String, String> {
    let tables = (format == "sqlite").then_some(5);
    validate(
        format,
        path,
        &Expected {
            rows,
            columns,
            tables,
        },
    )
}

fn refused(format: &str, path: &Path, named: &str) {
    let error = check(format, path, ROWS, 12).unwrap_err();
    assert!(error.contains(named), "{format}: {error}");
}

fn written(dir: &Dir) -> [(&'static str, PathBuf, &'static str); 6] {
    let at = |name: &str| dir.0.join(name);
    let files = [
        ("parquet", at("a.parquet"), ", codec=SNAPPY"),
        ("parquet", at("b.parquet"), ", codec=ZSTD"),
        ("arrow", at("c.arrow"), ""),
        ("csv", at("d.csv"), ""),
        ("tsv", at("e.tsv"), ""),
        ("jsonl", at("f.jsonl"), ""),
    ];
    columnar::parquet(&files[0].1, ROWS, SEED, Codec::Snappy).unwrap();
    columnar::parquet(&files[1].1, ROWS, SEED, Codec::Zstd).unwrap();
    columnar::arrow_ipc(&files[2].1, ROWS, SEED).unwrap();
    text::csv(&files[3].1, ROWS, SEED).unwrap();
    let commas = fs::read_to_string(&files[3].1).unwrap();
    let tabs: Vec<String> = commas
        .lines()
        .map(|line| line.splitn(12, ',').collect::<Vec<_>>().join("\t"))
        .collect();
    fs::write(&files[4].1, tabs.join("\n") + "\n").unwrap();
    text::jsonl(&files[5].1, ROWS, SEED).unwrap();
    files
}

#[test]
fn a_whole_file_of_each_format_is_accepted() {
    let dir = Dir::new("whole");
    for (format, path, extra) in written(&dir) {
        assert_eq!(
            check(format, &path, ROWS, 12).unwrap(),
            format!("{format} verified: 60 rows, 12 columns{extra}")
        );
        assert!(check(format, &path, ROWS + 1, 12)
            .unwrap_err()
            .contains("60 rows instead of 61"));
        assert!(check(format, &path, ROWS, 11)
            .unwrap_err()
            .contains("12 columns instead of 11"));
    }
}

#[test]
fn a_file_cut_short_is_refused() {
    let dir = Dir::new("cut");
    for (format, path, _) in written(&dir) {
        let whole = fs::read(&path).unwrap();
        fs::write(&path, &whole[..whole.len() / 2]).unwrap();
        assert!(check(format, &path, ROWS, 12).is_err(), "{format}");
        fs::write(&path, "").unwrap();
        assert!(check(format, &path, ROWS, 12).is_err(), "empty {format}");
    }
}

#[test]
fn a_lost_value_and_a_renamed_column_are_refused() {
    let dir = Dir::new("lost");
    let files = written(&dir);
    let csv = fs::read_to_string(&files[3].1).unwrap();
    let second = csv.lines().nth(1).unwrap();
    let mut cells: Vec<&str> = second.splitn(12, ',').collect();
    cells[8] = "";
    fs::write(&files[3].1, csv.replace(second, &cells.join(","))).unwrap();
    refused("csv", &files[3].1, "column region lost 1 values");
    fs::write(&files[3].1, csv.replacen("region", "area", 1)).unwrap();
    refused("csv", &files[3].1, "region");
    let jsonl = fs::read_to_string(&files[5].1).unwrap();
    fs::write(&files[5].1, jsonl.replacen("\"id\":1,", "\"id\":null,", 1)).unwrap();
    refused("jsonl", &files[5].1, "column id lost 1 values");
}

#[test]
fn a_table_cut_inside_its_last_value_is_refused() {
    let dir = Dir::new("last");
    for (format, path, _) in &written(&dir)[3..5] {
        let whole = fs::read(path).unwrap();
        fs::write(path, &whole[..whole.len() - 2]).unwrap();
        refused(format, path, "no line break");
    }
}

#[test]
fn a_number_or_a_flag_written_as_text_is_refused() {
    let dir = Dir::new("kinds");
    let path = written(&dir)[5].1.clone();
    let text = fs::read_to_string(&path).unwrap();
    for (from, to, named) in [
        ("\"id\":", "\"id\":\"", "column id is Utf8 instead of int64"),
        (
            "\"active\":",
            "\"active\":\"",
            "column active is Utf8 instead of bool",
        ),
    ] {
        let lines: Vec<String> = text
            .lines()
            .map(|line| {
                let (before, after) = line.split_once(from).unwrap();
                let (value, rest) = after.split_once(',').unwrap();
                format!("{before}{to}{value}\",{rest}\n")
            })
            .collect();
        fs::write(&path, lines.concat()).unwrap();
        refused("jsonl", &path, named);
    }
}

#[test]
fn a_table_of_the_database_keeps_its_names_and_values() {
    let dir = Dir::new("exported");
    let path = dir.0.join("orders.csv");
    let header = "id,ref_id,amount,label,note,payload,flag,created\n";
    fs::write(&path, format!("{header}1,2,,a,,,1,2024-01-01\n")).unwrap();
    check("csv", &path, 1, 8).unwrap();
    fs::write(&path, format!("{header}1,2,,,,,1,2024-01-01\n")).unwrap();
    assert!(check("csv", &path, 1, 8)
        .unwrap_err()
        .contains("column label lost 1 values"));
    fs::write(
        &path,
        header.replace("flag", "other") + "1,2,,a,,,1,2024-01-01\n",
    )
    .unwrap();
    assert!(check("csv", &path, 1, 8).unwrap_err().contains("flag"));
}

#[test]
fn a_database_is_checked_table_by_table() {
    let dir = Dir::new("tables");
    let path = dir.0.join("a.sqlite");
    sqlite::sqlite(&path, 10, SEED).unwrap();
    assert_eq!(
        check("sqlite", &path, 50, 8).unwrap(),
        "sqlite verified: 50 rows, 8 columns, 5 tables"
    );
    assert!(check("sqlite", &path, 49, 8)
        .unwrap_err()
        .contains("50 rows instead of 49"));
    assert!(check("sqlite", &path, 50, 9)
        .unwrap_err()
        .contains("8 columns instead of 9"));
    let one = Expected {
        rows: 50,
        columns: 8,
        tables: None,
    };
    assert!(validate("sqlite", &path, &one)
        .unwrap_err()
        .contains("5 tables instead of 1"));
}

#[test]
fn a_database_with_a_changed_name_or_value_is_refused() {
    for (change, named) in [
        ("ALTER TABLE orders RENAME TO x", "the tables are"),
        ("ALTER TABLE orders RENAME COLUMN label TO x", "label"),
        ("UPDATE orders SET label = NULL", "label lost a value"),
        (
            "UPDATE orders SET ref_id = 'text'",
            "ref_id is Text instead of int64",
        ),
    ] {
        let dir = Dir::new("changed");
        let path = dir.0.join("a.sqlite");
        sqlite::sqlite(&path, 10, SEED).unwrap();
        rusqlite::Connection::open(&path)
            .unwrap()
            .execute_batch(change)
            .unwrap();
        let error = check("sqlite", &path, 50, 8).unwrap_err();
        assert!(error.contains(named), "{change}: {error}");
    }
}

#[test]
fn a_format_without_a_validator_is_refused() {
    let dir = Dir::new("none");
    refused("xlsx", &dir.0, "no validator reads 'xlsx'");
}
