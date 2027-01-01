use crate::common;
use crate::common::dirs::names as directory_entries;
use crate::common::options::options_for as options;

use common::{inspect, write_file};
use iqleb_core::{convert, convert_to_writer, OutputFormat};
use std::path::{Path, PathBuf};

const READ_LIMIT: usize = 4_096;

fn wide_csv(dir: &Path, name: &str, width: usize) -> PathBuf {
    let header = (0..width)
        .map(|i| format!("c{i}"))
        .collect::<Vec<_>>()
        .join(",");
    let record = (0..width)
        .map(|i| i.to_string())
        .collect::<Vec<_>>()
        .join(",");
    write_file(dir, name, format!("{header}\n{record}\n"))
}

#[test]
fn json_and_jsonl_refuse_a_table_wider_than_the_reader_accepts() {
    for (to, name) in [
        (OutputFormat::Json, "wide.json"),
        (OutputFormat::Jsonl, "wide.jsonl"),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let input = wide_csv(dir.path(), "wide.csv", READ_LIMIT + 1);
        let output = dir.path().join(name);
        let err = convert(&input, &output, &options(to), |_| {}).unwrap_err();
        assert_eq!(err.kind(), "json-field-limit", "{err}");
        assert_eq!(err.fields(), vec![("columns", "4097".to_string())]);
        let message = err.to_string();
        assert!(message.contains("4,096"), "{message}");
        assert!(message.contains("CSV, Parquet, or Arrow"), "{message}");
        assert!(!message.contains("crafted"), "{message}");
        assert_eq!(directory_entries(dir.path()), ["wide.csv"]);
    }
}

#[test]
fn a_refused_json_conversion_leaves_an_existing_output_untouched() {
    let dir = tempfile::tempdir().unwrap();
    let input = wide_csv(dir.path(), "wide.csv", READ_LIMIT + 1);
    let output = write_file(dir.path(), "wide.jsonl", "keep me");
    let err = convert(&input, &output, &options(OutputFormat::Jsonl), |_| {}).unwrap_err();
    assert_eq!(err.kind(), "json-field-limit", "{err}");
    assert_eq!(std::fs::read(&output).unwrap(), b"keep me");
    assert_eq!(directory_entries(dir.path()), ["wide.csv", "wide.jsonl"]);
}

#[test]
fn a_columnar_table_wider_than_the_reader_accepts_is_refused_by_json_and_jsonl() {
    let dir = tempfile::tempdir().unwrap();
    let csv = wide_csv(dir.path(), "wide.csv", READ_LIMIT + 1);
    let parquet = dir.path().join("wide.parquet");
    convert(&csv, &parquet, &options(OutputFormat::Parquet), |_| {}).unwrap();
    for (to, name) in [
        (OutputFormat::Json, "wide.json"),
        (OutputFormat::Jsonl, "wide.jsonl"),
    ] {
        let output = dir.path().join(name);
        let err = convert(&parquet, &output, &options(to), |_| {}).unwrap_err();
        assert_eq!(err.kind(), "json-field-limit", "{err}");
        assert!(!output.exists());
    }
    assert_eq!(directory_entries(dir.path()), ["wide.csv", "wide.parquet"]);
}

#[test]
fn json_and_jsonl_still_write_exactly_the_reader_limit_and_read_it_back() {
    for (to, name) in [
        (OutputFormat::Json, "fits.json"),
        (OutputFormat::Jsonl, "fits.jsonl"),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let input = wide_csv(dir.path(), "fits.csv", READ_LIMIT);
        let output = dir.path().join(name);
        convert(&input, &output, &options(to), |_| {}).unwrap();
        assert_eq!(inspect(&output).columns.len(), READ_LIMIT);
    }
}

#[test]
fn a_table_wider_than_the_reader_limit_still_converts_to_csv_and_parquet() {
    let dir = tempfile::tempdir().unwrap();
    let input = wide_csv(dir.path(), "wide.csv", READ_LIMIT + 1);
    for (to, name) in [
        (OutputFormat::Parquet, "wide.parquet"),
        (OutputFormat::Arrow, "wide.arrow"),
    ] {
        let output = dir.path().join(name);
        convert(&input, &output, &options(to), |_| {}).unwrap();
        assert_eq!(inspect(&output).columns.len(), READ_LIMIT + 1);
    }
}

#[test]
fn streaming_json_and_jsonl_refuse_a_wide_table_before_writing_a_byte() {
    for to in [OutputFormat::Json, OutputFormat::Jsonl] {
        let dir = tempfile::tempdir().unwrap();
        let input = wide_csv(dir.path(), "wide.csv", READ_LIMIT + 1);
        let mut written = Vec::new();
        let err = convert_to_writer(&input, &options(to), &mut written, |_| {}).unwrap_err();
        assert_eq!(err.kind(), "json-field-limit", "{err}");
        assert!(written.is_empty());
    }
}
