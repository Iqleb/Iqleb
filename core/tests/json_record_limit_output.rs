use crate::common;
use crate::common::dirs::names as directory_entries;
use crate::common::options::options_for as options;

use common::{inspect, write_file};
use iqleb_core::{convert, convert_to_writer, OutputFormat};
use std::path::{Path, PathBuf};

const READ_LIMIT: usize = 16 * 1024 * 1024;
const FRAME: usize = r#"{"s":""}"#.len();

fn single_cell_csv(dir: &Path, cell: &str) -> PathBuf {
    write_file(dir, "in.csv", format!("s\n{cell}\n"))
}

const TARGETS: [(OutputFormat, &str); 2] = [
    (OutputFormat::Json, "out.json"),
    (OutputFormat::Jsonl, "out.jsonl"),
];

#[test]
fn a_record_over_the_reader_limit_is_refused_before_the_output_is_committed() {
    for (to, name) in TARGETS {
        let dir = tempfile::tempdir().unwrap();
        let input = write_file(
            dir.path(),
            "in.csv",
            format!("s\na\n{}\nc\n", "x".repeat(READ_LIMIT - FRAME + 1)),
        );
        let output = write_file(dir.path(), name, "keep me");
        let err = convert(&input, &output, &options(to), |_| {}).unwrap_err();
        assert_eq!(err.kind(), "json-record-limit", "{err}");
        assert_eq!(
            err.fields(),
            vec![
                ("row", "2".to_string()),
                ("size", (READ_LIMIT + 1).to_string()),
                ("limit", READ_LIMIT.to_string()),
            ]
        );
        let message = err.to_string();
        assert!(message.contains("Record 2"), "{message}");
        assert!(message.contains("16.0 MiB"), "{message}");
        assert!(message.contains("Parquet, Arrow or CSV"), "{message}");
        assert!(!message.contains("crafted"), "{message}");
        assert_eq!(std::fs::read(&output).unwrap(), b"keep me");
        assert_eq!(directory_entries(dir.path()), ["in.csv", name]);
    }
}

#[test]
fn a_record_of_exactly_the_reader_limit_is_written_and_read_back() {
    let dir = tempfile::tempdir().unwrap();
    let input = single_cell_csv(dir.path(), &"x".repeat(READ_LIMIT - FRAME));
    let output = dir.path().join("out.jsonl");
    convert(&input, &output, &options(OutputFormat::Jsonl), |_| {}).unwrap();
    assert_eq!(inspect(&output).columns.len(), 1);
}

#[test]
fn streaming_output_stops_before_the_oversize_record() {
    for (to, expected) in [
        (OutputFormat::Jsonl, "{\"s\":\"a\"}\n"),
        (OutputFormat::Json, "[\n  {\"s\":\"a\"}"),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let input = write_file(
            dir.path(),
            "in.csv",
            format!("s\na\n{}\n", "x".repeat(READ_LIMIT)),
        );
        let mut written = Vec::new();
        let err = convert_to_writer(&input, &options(to), &mut written, |_| {}).unwrap_err();
        assert_eq!(err.kind(), "json-record-limit", "{err}");
        assert_eq!(String::from_utf8(written).unwrap(), expected);
    }
}
