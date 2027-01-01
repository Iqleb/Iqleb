use crate::common;

use common::write_file;
use iqleb_core::{convert, ConvertOptions, CsvOptions, IqlebError};
use std::path::Path;
fn refusal(input: &Path, csv: CsvOptions) -> IqlebError {
    let options = ConvertOptions {
        csv,
        ..Default::default()
    };
    convert(input, &input.with_extension("parquet"), &options, |_| {})
        .expect_err("a row with the wrong number of fields must be refused")
}

fn assert_refused_at(input: &Path, csv: CsvOptions, line: usize, expected: usize, got: usize) {
    let err = refusal(input, csv);
    assert_eq!(err.kind(), "read-failed", "{err}");
    let message = err.to_string();
    assert!(
        message.contains(&format!(
            "line {line} has {got} fields where {expected} expected"
        )),
        "{message}"
    );
    assert!(!message.contains("unequal lengths"), "{message}");
}

fn rows(pad: usize, lines: &[&str], ending: &str) -> String {
    let mut all = vec!["a,b,c".to_string()];
    all.extend((0..pad).map(|i| format!("{i},{i},{i}")));
    all.extend(lines.iter().map(|l| l.to_string()));
    all.join(ending) + ending
}

#[test]
fn a_short_row_in_the_inference_sample_names_its_file_line() {
    let dir = tempfile::tempdir().unwrap();
    let cases = [
        ("crlf.csv", rows(0, &["1,2,3", "4,5"], "\r\n"), 3),
        ("blank.csv", rows(0, &["", "1,2,3", "", "4,5"], "\n"), 5),
        ("quoted.csv", rows(0, &["1,\"x", "y\",3", "4,5"], "\n"), 4),
        ("long.csv", rows(0, &["1,2,3", "4,5,6,7"], "\r\n"), 3),
    ];
    for (name, content, line) in cases {
        let input = write_file(dir.path(), name, content);
        let got = if name == "long.csv" { 4 } else { 2 };
        assert_refused_at(&input, CsvOptions::default(), line, 3, got);
    }
}

#[test]
fn a_short_row_after_the_inference_sample_names_its_file_line() {
    let dir = tempfile::tempdir().unwrap();
    let cases = [
        (
            "late-crlf.csv",
            rows(10_000, &["1,2,3", "4,5"], "\r\n"),
            10_003,
        ),
        (
            "late-blank.csv",
            rows(10_000, &["", "1,2,3", "", "4,5"], "\n"),
            10_005,
        ),
        (
            "late-quoted.csv",
            rows(10_000, &["1,\"x", "y\",3", "4,5"], "\n"),
            10_004,
        ),
    ];
    for (name, content, line) in cases {
        let input = write_file(dir.path(), name, content);
        assert_refused_at(&input, CsvOptions::default(), line, 3, 2);
    }
}

#[test]
fn a_short_row_in_a_tab_separated_file_names_its_file_line() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "short.tsv", "a\tb\tc\r\n1\t2\t3\r\n4\t5\r\n");
    assert_refused_at(&input, CsvOptions::default(), 3, 3, 2);
}

#[test]
fn a_short_row_without_a_header_names_its_file_line() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "bare.csv", "1,2,3\r\n4,5\r\n");
    let csv = CsvOptions {
        has_header: false,
        ..Default::default()
    };
    assert_refused_at(&input, csv, 2, 3, 2);
}
