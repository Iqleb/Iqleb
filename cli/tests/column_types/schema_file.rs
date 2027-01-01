use super::support::*;
use crate::common;
use common::{stderr_of, stdout_of, write_file};
use std::path::Path;

fn schema(dir: &Path, text: &str) -> String {
    write_file(dir, "schema.json", text)
        .to_str()
        .unwrap()
        .to_string()
}

#[test]
fn schema_file_declares_types_and_command_line_overrides_it() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "data.csv", LEADING_ZEROS);
    let file = schema(
        dir.path(),
        "{\"version\": 1, \"columns\": {\"id\": \"text\", \"qty\": \"int64\"}}",
    );
    let from_file = run(&["convert", "--schema-file", &file, input.to_str().unwrap()]);
    assert!(from_file.status.success(), "{}", stderr_of(&from_file));
    assert_eq!(
        arrow_types(&dir.path().join("data.parquet")),
        ["Utf8", "Int64"]
    );
    let overridden = run(&[
        "convert",
        "--overwrite",
        "--schema-file",
        &file,
        "--column-type",
        "qty=text",
        input.to_str().unwrap(),
    ]);
    assert!(overridden.status.success(), "{}", stderr_of(&overridden));
    assert_eq!(
        arrow_types(&dir.path().join("data.parquet")),
        ["Utf8", "Utf8"]
    );
    let inspected = run(&[
        "inspect",
        "--json",
        "--schema-file",
        &file,
        input.to_str().unwrap(),
    ]);
    let report: serde_json::Value = serde_json::from_str(&stdout_of(&inspected)).unwrap();
    assert_eq!(report["columnTypes"]["requested"][1]["type"], "int64");
}

#[test]
fn schema_file_names_may_contain_equals_signs() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "data.csv", "a=b,qty\n1,2\n");
    let file = schema(dir.path(), "{\"version\":1,\"columns\":{\"a=b\":\"text\"}}");
    let output = run(&["convert", "--schema-file", &file, input.to_str().unwrap()]);
    assert!(output.status.success(), "{}", stderr_of(&output));
    assert_eq!(
        arrow_types(&dir.path().join("data.parquet")),
        ["Utf8", "Int64"]
    );
}

#[test]
fn malformed_schema_files_exit_2_and_write_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "data.csv", LEADING_ZEROS);
    let oversize = format!(
        "{{\"version\":1,\"columns\":{{}},\"pad\":\"{}\"}}",
        "x".repeat(1024 * 1024)
    );
    for (text, message) in [
        ("{\"version\":2,\"columns\":{}}", "unsupported version 2"),
        (
            "{\"version\":1,\"columns\":{},\"extra\":1}",
            "unknown field `extra`",
        ),
        (
            "{\"version\":1,\"columns\":{\"id\":\"text\",\"id\":\"int64\"}}",
            "declared more than once",
        ),
        (
            "{\"version\":1,\"columns\":{\"id\":5}}",
            "expected a string",
        ),
        ("{\"version\":\"1\",\"columns\":{}}", "invalid type"),
        ("{\"version\":1}", "missing field `columns`"),
        (
            "{\"version\":1,\"columns\":{\"id\":\"blob\"}}",
            "column 'id': unknown column type 'blob'",
        ),
        (
            "{\"version\":1,\"columns\":{\"\":\"text\"}}",
            "must not be empty",
        ),
        ("not json", "expected"),
        (oversize.as_str(), "larger than 1048576 bytes"),
    ] {
        let file = schema(dir.path(), text);
        let output = run(&["convert", "--schema-file", &file, input.to_str().unwrap()]);
        assert_eq!(output.status.code(), Some(2), "{message}");
        assert!(
            stderr_of(&output).contains(message),
            "{message}: {}",
            stderr_of(&output)
        );
    }
    let file = write_file(
        dir.path(),
        "schema.json",
        b"{\"version\":1,\"columns\":{\"\xff\":\"text\"}}",
    );
    let output = run(&[
        "convert",
        "--schema-file",
        file.to_str().unwrap(),
        input.to_str().unwrap(),
    ]);
    assert_eq!(output.status.code(), Some(2));
    assert!(stderr_of(&output).contains("not valid UTF-8"));
    let missing = dir.path().join("absent.json");
    let output = run(&[
        "convert",
        "--schema-file",
        missing.to_str().unwrap(),
        input.to_str().unwrap(),
    ]);
    assert_eq!(output.status.code(), Some(2));
    let output = run(&[
        "convert",
        "--schema-file",
        dir.path().to_str().unwrap(),
        input.to_str().unwrap(),
    ]);
    assert_eq!(output.status.code(), Some(2));
    assert!(stderr_of(&output).contains("not a regular file"));
    assert!(!dir.path().join("data.parquet").exists());
}

#[test]
fn a_schema_file_of_exactly_the_size_limit_is_read_and_one_byte_more_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "data.csv", LEADING_ZEROS);
    let body = "{\"version\":1,\"columns\":{\"id\":\"text\"}}";
    let padded = |length: usize| format!("{body}{}", " ".repeat(length - body.len()));
    let file = schema(dir.path(), &padded(1024 * 1024));
    let accepted = run(&["convert", "--schema-file", &file, input.to_str().unwrap()]);
    assert!(accepted.status.success(), "{}", stderr_of(&accepted));
    assert_eq!(
        arrow_types(&dir.path().join("data.parquet")),
        ["Utf8", "Int64"]
    );
    let file = schema(dir.path(), &padded(1024 * 1024 + 1));
    let refused = run(&["convert", "--schema-file", &file, input.to_str().unwrap()]);
    assert_eq!(refused.status.code(), Some(2));
    assert!(
        stderr_of(&refused).contains("larger than 1048576 bytes"),
        "{}",
        stderr_of(&refused)
    );
}

#[test]
fn a_schema_file_may_start_with_a_byte_order_mark() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "data.csv", LEADING_ZEROS);
    let file = schema(
        dir.path(),
        "\u{feff}{\"version\": 1, \"columns\": {\"id\": \"text\"}}",
    );
    let output = run(&["convert", "--schema-file", &file, input.to_str().unwrap()]);
    assert!(output.status.success(), "{}", stderr_of(&output));
    assert_eq!(arrow_types(&dir.path().join("data.parquet"))[0], "Utf8");
}
