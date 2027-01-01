use super::support::*;
use crate::common;
use common::write_file;
use iqleb_core::{convert, convert_to_writer, ConvertOptions, OutputFormat};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

fn late_zip_csv(dir: &Path, late: &str) -> PathBuf {
    let mut text = String::from("id,zip\n");
    for i in 0..10_050 {
        if i == 10_020 {
            writeln!(text, "{i},{late}").unwrap();
        } else {
            writeln!(text, "{i},{}", 10_000 + i % 80_000).unwrap();
        }
    }
    write_file(dir, "late.csv", text)
}

#[test]
fn csv_widens_an_integer_column_for_a_late_zero_padded_code() {
    let dir = tempfile::tempdir().unwrap();
    let input = late_zip_csv(dir.path(), "02134");
    let output = dir.path().join("late.jsonl");
    let options = ConvertOptions {
        to: OutputFormat::Jsonl,
        ..Default::default()
    };
    let report = convert(&input, &output, &options, |_| {}).unwrap();
    assert_eq!(report.rows, 10_050);
    assert_eq!(report.notes.len(), 1, "{:?}", report.notes);
    assert!(report.notes[0].contains("'zip'"), "{}", report.notes[0]);
    let text = std::fs::read_to_string(&output).unwrap();
    assert!(text.contains("{\"id\":10020,\"zip\":\"02134\"}"));
    assert!(text.contains("{\"id\":10021,\"zip\":\"20021\"}"));

    let parquet = dir.path().join("late.parquet");
    convert(&input, &parquet, &ConvertOptions::default(), |_| {}).unwrap();
    assert_eq!(
        schema_types(&parquet),
        vec![
            ("id".to_string(), "integer".to_string()),
            ("zip".to_string(), "string".to_string()),
        ]
    );
}

#[test]
fn csv_integer_column_keeps_late_ordinary_integers() {
    let dir = tempfile::tempdir().unwrap();
    for late in ["0", "-5", "10", "-0", "9223372036854775807"] {
        let input = late_zip_csv(dir.path(), late);
        let output = dir.path().join("late.parquet");
        let report = convert(&input, &output, &ConvertOptions::default(), |_| {}).unwrap();
        assert!(report.notes.is_empty(), "{late}: {:?}", report.notes);
        assert_eq!(
            schema_types(&output),
            vec![
                ("id".to_string(), "integer".to_string()),
                ("zip".to_string(), "integer".to_string()),
            ],
            "{late}"
        );
    }
}

#[test]
fn csv_widens_a_late_integer_out_of_the_i64_range() {
    let dir = tempfile::tempdir().unwrap();
    let input = late_zip_csv(dir.path(), "9223372036854775808");
    let output = dir.path().join("late.jsonl");
    let options = ConvertOptions {
        to: OutputFormat::Jsonl,
        ..Default::default()
    };
    let report = convert(&input, &output, &options, |_| {}).unwrap();
    assert_eq!(report.notes.len(), 1, "{:?}", report.notes);
    let text = std::fs::read_to_string(&output).unwrap();
    assert!(text.contains("{\"id\":10020,\"zip\":\"9223372036854775808\"}"));
}

#[test]
fn csv_widens_a_zero_padded_integer_together_with_another_bad_value_in_one_retry() {
    let dir = tempfile::tempdir().unwrap();
    let mut text = String::from("id,zip,ratio,qty,day\n");
    for i in 0..10_050 {
        if i == 10_020 {
            writeln!(text, "{i},02134,n/a,007,2024-13-45").unwrap();
        } else {
            writeln!(text, "{i},{},1.5,{i},2024-01-02", 10_000 + i % 80_000).unwrap();
        }
    }
    let input = write_file(dir.path(), "multi.csv", text);
    let output = dir.path().join("multi.parquet");
    let (mut runs, mut last) = (1, 0);
    let report = convert(&input, &output, &ConvertOptions::default(), |p| {
        runs += usize::from(p.rows < last);
        last = p.rows;
    })
    .unwrap();
    assert!(runs <= 2, "{runs} runs");
    assert_eq!(report.notes.len(), 1, "{:?}", report.notes);
    assert!(
        report.notes[0].starts_with("Read columns 'zip', 'ratio', 'qty', 'day' as text"),
        "{}",
        report.notes[0]
    );
    let widened = |name: &str| (name.to_string(), "string".to_string());
    assert_eq!(
        schema_types(&output),
        vec![
            ("id".to_string(), "integer".to_string()),
            widened("zip"),
            widened("ratio"),
            widened("qty"),
            widened("day"),
        ]
    );
}

#[test]
fn a_late_zero_padded_integer_streamed_to_a_writer_names_the_line_that_holds_it() {
    let dir = tempfile::tempdir().unwrap();
    let input = late_zip_csv(dir.path(), "02134");
    let options = ConvertOptions {
        to: OutputFormat::Jsonl,
        ..Default::default()
    };
    let err = convert_to_writer(&input, &options, std::io::sink(), |_| {}).unwrap_err();
    assert_eq!(err.kind(), "value-out-of-range", "{err}");
    let message = err.to_string();
    assert!(message.starts_with("Column 'zip' "), "{message}");
    assert!(message.contains(" at line 10022"), "{message}");
}

fn late_rate_csv(dir: &Path, late: &str) -> PathBuf {
    let mut text = String::from(
        "id,rate
",
    );
    for i in 0..10_050 {
        if i == 10_020 {
            writeln!(text, "{i},{late}").unwrap();
        } else {
            writeln!(text, "{i},{}.25", 10_000 + i % 80_000).unwrap();
        }
    }
    write_file(dir, "latef.csv", text)
}

#[test]
fn csv_widens_a_float_column_for_a_late_zero_padded_decimal_code() {
    let dir = tempfile::tempdir().unwrap();
    let input = late_rate_csv(dir.path(), "0101.21");
    let output = dir.path().join("latef.jsonl");
    let options = ConvertOptions {
        to: OutputFormat::Jsonl,
        ..Default::default()
    };
    let report = convert(&input, &output, &options, |_| {}).unwrap();
    assert_eq!(report.rows, 10_050);
    assert_eq!(report.notes.len(), 1, "{:?}", report.notes);
    assert!(report.notes[0].contains("'rate'"), "{}", report.notes[0]);
    let text = std::fs::read_to_string(&output).unwrap();
    assert!(text.contains("{\"id\":10020,\"rate\":\"0101.21\"}"));
    assert!(text.contains("{\"id\":10021,\"rate\":\"20021.25\"}"));

    let parquet = dir.path().join("latef.parquet");
    convert(&input, &parquet, &ConvertOptions::default(), |_| {}).unwrap();
    assert_eq!(
        schema_types(&parquet),
        vec![
            ("id".to_string(), "integer".to_string()),
            ("rate".to_string(), "string".to_string()),
        ]
    );
}

#[test]
fn csv_float_column_keeps_late_ordinary_floats() {
    let dir = tempfile::tempdir().unwrap();
    for late in [
        "0.5", "-0.25", "0e5", "1.50", "0", "-0.0", "1e5", "NaN", "inf", "-inf", ".5",
    ] {
        let input = late_rate_csv(dir.path(), late);
        let output = dir.path().join("latef.parquet");
        let report = convert(&input, &output, &ConvertOptions::default(), |_| {}).unwrap();
        assert!(report.notes.is_empty(), "{late}: {:?}", report.notes);
        assert_eq!(
            schema_types(&output),
            vec![
                ("id".to_string(), "integer".to_string()),
                ("rate".to_string(), "float".to_string()),
            ],
            "{late}"
        );
    }
}

#[test]
fn a_late_zero_padded_decimal_streamed_to_a_writer_names_the_line_that_holds_it() {
    let dir = tempfile::tempdir().unwrap();
    let input = late_rate_csv(dir.path(), "0101.21");
    let options = ConvertOptions {
        to: OutputFormat::Jsonl,
        ..Default::default()
    };
    let err = convert_to_writer(&input, &options, std::io::sink(), |_| {}).unwrap_err();
    assert_eq!(err.kind(), "value-out-of-range", "{err}");
    let message = err.to_string();
    assert!(message.starts_with("Column 'rate' "), "{message}");
    assert!(message.contains("'0101.21'"), "{message}");
    assert!(message.contains(" at line 10022"), "{message}");
}
