use super::support::*;
use crate::common;
use common::write_file;
use iqleb_core::{convert, convert_to_writer, ConvertOptions, OutputFormat};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

fn late_date_time_csv(dir: &Path, late: &str) -> PathBuf {
    let mut text = String::from("id,day\n");
    for i in 0..10_050 {
        if i == 10_020 {
            writeln!(text, "{i},{late}").unwrap();
        } else {
            writeln!(text, "{i},2024-01-{:02}", i % 28 + 1).unwrap();
        }
    }
    write_file(dir, "events.csv", text)
}

#[test]
fn csv_date_column_widens_instead_of_dropping_a_late_time_of_day() {
    let dir = tempfile::tempdir().unwrap();
    for late in [
        "2024-03-05T17:45:30",
        "2024-03-06 23:59:59.999",
        "2024-03-07T10:00:00+05:00",
    ] {
        let input = late_date_time_csv(dir.path(), late);
        let output = dir.path().join("events.jsonl");
        let options = ConvertOptions {
            to: OutputFormat::Jsonl,
            ..Default::default()
        };
        let report = convert(&input, &output, &options, |_| {}).unwrap();
        assert_eq!(report.notes.len(), 1, "{late}: {:?}", report.notes);
        assert!(report.notes[0].contains("'day'"), "{}", report.notes[0]);
        let text = std::fs::read_to_string(&output).unwrap();
        assert!(
            text.contains(&format!("{{\"id\":10020,\"day\":\"{late}\"}}")),
            "{late}"
        );
        assert!(text.contains("{\"id\":10021,\"day\":\"2024-01-26\"}"));
    }
}

#[test]
fn csv_date_column_keeps_late_date_only_values_as_dates() {
    let dir = tempfile::tempdir().unwrap();
    let input = late_date_time_csv(dir.path(), "2024-03-05");
    let output = dir.path().join("events.parquet");
    let report = convert(&input, &output, &ConvertOptions::default(), |_| {}).unwrap();
    assert!(report.notes.is_empty(), "{:?}", report.notes);
    assert_eq!(
        schema_types(&output),
        vec![
            ("id".to_string(), "integer".to_string()),
            ("day".to_string(), "date".to_string()),
        ]
    );
}

fn impossible_sampled_inputs(dir: &Path) -> [(PathBuf, &'static str); 4] {
    [
        ("zero-date.csv", "shipped", "0000-00-00", "2024-01-02"),
        ("feb-30.csv", "shipped", "2024-02-30", "2024-01-02"),
        (
            "zero-timestamp.csv",
            "created",
            "0000-00-00 00:00:00",
            "2024-01-01 10:00:00",
        ),
        (
            "bad-time.csv",
            "created",
            "2024-01-01 25:61:00",
            "2024-01-01 10:00:00",
        ),
    ]
    .map(|(name, column, impossible, valid)| {
        let text = format!("id,{column}\n1,{impossible}\n2,{valid}\n");
        (write_file(dir, name, text), column)
    })
}

#[test]
fn csv_reads_a_column_with_an_impossible_sampled_date_as_text_without_a_note() {
    let dir = tempfile::tempdir().unwrap();
    for (input, column) in impossible_sampled_inputs(dir.path()) {
        let output = input.with_extension("parquet");
        let report = convert(&input, &output, &ConvertOptions::default(), |_| {})
            .unwrap_or_else(|e| panic!("convert {}: {e}", input.display()));
        assert_eq!(report.rows, 2);
        assert!(report.notes.is_empty(), "{:?}", report.notes);
        let types = vec![
            ("id".to_string(), "integer".to_string()),
            (column.to_string(), "string".to_string()),
        ];
        assert_eq!(schema_types(&output), types);

        let info = iqleb_core::inspect(&input, None).unwrap();
        assert_eq!(common::schema_of(&info), types);
        assert!(info.notes.is_empty(), "{:?}", info.notes);
    }
}

#[test]
fn an_impossible_sampled_date_streams_to_a_writer_as_text() {
    let dir = tempfile::tempdir().unwrap();
    let options = ConvertOptions {
        to: OutputFormat::Jsonl,
        ..Default::default()
    };
    for (input, column) in impossible_sampled_inputs(dir.path()) {
        let mut written = Vec::new();
        let report = convert_to_writer(&input, &options, &mut written, |_| {})
            .unwrap_or_else(|e| panic!("stream {}: {e}", input.display()));
        assert_eq!(report.rows, 2);
        assert!(report.notes.is_empty(), "{:?}", report.notes);
        let first: serde_json::Value =
            serde_json::from_slice(written.split(|b| *b == b'\n').next().unwrap()).unwrap();
        assert!(first[column].is_string(), "{first}");
    }
}

#[test]
fn a_valid_sampled_date_and_timestamp_keep_their_types() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "valid.csv",
        "id,day,at\n1,2024-02-29,2024-01-01 10:00:00\n2,2024-01-02,2024-01-01T11:00:00\n",
    );
    let output = dir.path().join("valid.parquet");
    let report = convert(&input, &output, &ConvertOptions::default(), |_| {}).unwrap();
    assert!(report.notes.is_empty(), "{:?}", report.notes);
    assert_eq!(
        schema_types(&output),
        vec![
            ("id".to_string(), "integer".to_string()),
            ("day".to_string(), "date".to_string()),
            ("at".to_string(), "timestamp".to_string()),
        ]
    );
}
