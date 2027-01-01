use crate::common::options::options_for;
use iqleb_core::{convert, ConvertOptions, OutputFormat};
use std::path::{Path, PathBuf};

const RECORD_LIMIT: usize = 16 * 1024 * 1024;

fn jsonl_record_of_length(dir: &Path, name: &str, length: usize) -> PathBuf {
    let path = dir.join(name);
    let line = format!("{{\"a\":\"{}\"}}\n", "x".repeat(length - 8));
    std::fs::write(&path, line).unwrap();
    path
}

fn to_csv() -> ConvertOptions {
    options_for(OutputFormat::Csv)
}

#[test]
fn the_record_limit_refusal_names_mebibytes() {
    let dir = tempfile::tempdir().unwrap();
    let input = jsonl_record_of_length(dir.path(), "over.jsonl", RECORD_LIMIT + 1);
    let err = convert(&input, &dir.path().join("o.csv"), &to_csv(), |_| {}).unwrap_err();
    let message = err.to_string();
    assert!(
        message.contains("line 1 is larger than the 16.0 MiB safety limit"),
        "{message}"
    );
    assert!(!message.contains(" MB"), "{message}");
}

#[test]
fn records_up_to_sixteen_mebibytes_convert_and_one_byte_more_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    for length in [RECORD_LIMIT - 1, RECORD_LIMIT] {
        let input = jsonl_record_of_length(dir.path(), "edge.jsonl", length);
        let report = convert(&input, &dir.path().join("o.csv"), &to_csv(), |_| {})
            .unwrap_or_else(|e| panic!("a {length}-byte record must convert: {e}"));
        assert_eq!(report.rows, 1);
    }
    let input = jsonl_record_of_length(dir.path(), "over.jsonl", RECORD_LIMIT + 1);
    let err = convert(&input, &dir.path().join("o2.csv"), &to_csv(), |_| {}).unwrap_err();
    assert!(err.to_string().contains("16.0 MiB"), "{err}");
}

#[test]
fn the_writer_side_record_limit_names_mebibytes() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("in.csv");
    std::fs::write(&input, format!("s\n{}\n", "x".repeat(RECORD_LIMIT))).unwrap();
    let options = options_for(OutputFormat::Jsonl);
    let err = convert(&input, &dir.path().join("o.jsonl"), &options, |_| {}).unwrap_err();
    assert_eq!(err.kind(), "json-record-limit");
    assert!(
        err.to_string()
            .contains("over the 16.0 MiB single-record limit"),
        "{err}"
    );
}
