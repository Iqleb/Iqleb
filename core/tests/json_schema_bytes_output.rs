use crate::common;
use crate::common::dirs::names as directory_entries;
use crate::common::options::options_for as options;

use common::write_file;
use iqleb_core::{
    convert, convert_to_writer, verify_output, CsvOptions, DelimitedOutputOptions, OutputFormat,
};
use std::path::{Path, PathBuf};

fn named_csv(dir: &Path, name: &str, columns: usize, width: usize) -> PathBuf {
    let header = (0..columns)
        .map(|i| format!("{}{i:04}", "n".repeat(width - 4)))
        .collect::<Vec<_>>()
        .join(",");
    let record = vec!["1"; columns].join(",");
    write_file(dir, name, format!("{header}\n{record}\n"))
}

#[test]
fn json_and_jsonl_refuse_column_names_past_the_reader_schema_limit() {
    for (to, name) in [
        (OutputFormat::Json, "wide.json"),
        (OutputFormat::Jsonl, "wide.jsonl"),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let input = named_csv(dir.path(), "wide.csv", 1_100, 1_000);
        let output = dir.path().join(name);
        let err = convert(&input, &output, &options(to), |_| {}).unwrap_err();
        assert_eq!(err.kind(), "json-schema-limit", "{err}");
        assert_eq!(
            err.fields(),
            vec![
                ("size", "1100000".to_string()),
                ("limit", "1048576".to_string())
            ]
        );
        let message = err.to_string();
        assert!(message.contains("1.0 MiB"), "{message}");
        assert!(message.contains("CSV, Parquet, or Arrow"), "{message}");
        assert!(!message.contains("crafted"), "{message}");
        assert_eq!(directory_entries(dir.path()), ["wide.csv"]);
    }
}

#[test]
fn a_refused_schema_size_leaves_an_existing_output_untouched() {
    let dir = tempfile::tempdir().unwrap();
    let input = named_csv(dir.path(), "wide.csv", 1_100, 1_000);
    let output = write_file(dir.path(), "wide.jsonl", "keep me");
    let err = convert(&input, &output, &options(OutputFormat::Jsonl), |_| {}).unwrap_err();
    assert_eq!(err.kind(), "json-schema-limit", "{err}");
    assert_eq!(std::fs::read(&output).unwrap(), b"keep me");
    assert_eq!(directory_entries(dir.path()), ["wide.csv", "wide.jsonl"]);
}

#[test]
fn streaming_json_and_jsonl_refuse_oversized_names_before_writing_a_byte() {
    for to in [OutputFormat::Json, OutputFormat::Jsonl] {
        let dir = tempfile::tempdir().unwrap();
        let input = named_csv(dir.path(), "wide.csv", 1_100, 1_000);
        let mut written = Vec::new();
        let err = convert_to_writer(&input, &options(to), &mut written, |_| {}).unwrap_err();
        assert_eq!(err.kind(), "json-schema-limit", "{err}");
        assert!(written.is_empty());
    }
}

#[test]
fn names_totalling_exactly_the_limit_still_convert_and_verify() {
    for (to, name) in [
        (OutputFormat::Json, "fits.json"),
        (OutputFormat::Jsonl, "fits.jsonl"),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let input = named_csv(dir.path(), "fits.csv", 4_096, 256);
        let output = dir.path().join(name);
        convert(&input, &output, &options(to), |_| {}).unwrap();
        verify_output(
            &input,
            &output,
            to,
            1,
            None,
            &CsvOptions::default(),
            &DelimitedOutputOptions::default(),
        )
        .unwrap();
        let one_over = named_csv(dir.path(), "over.csv", 4_096, 257);
        let err = convert(&one_over, &dir.path().join("over"), &options(to), |_| {}).unwrap_err();
        assert_eq!(err.kind(), "json-schema-limit", "{err}");
    }
}
