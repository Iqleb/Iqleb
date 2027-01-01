use crate::common;

use common::{convert_to, write_file};
use iqleb_core::{convert, ConvertOptions, IqlebError, OutputFormat};

fn csv_of(content: &str) -> String {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "wrapper.json", content);
    std::fs::read_to_string(convert_to(&input, OutputFormat::Csv)).unwrap()
}

fn refusal_of(content: &str) -> String {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "wrapper.json", content);
    let output = dir.path().join("out.csv");
    let options = ConvertOptions {
        to: OutputFormat::Csv,
        ..Default::default()
    };
    match convert(&input, &output, &options, |_| {}) {
        Err(error @ IqlebError::InvalidData { .. }) => error.to_string(),
        other => panic!("expected the wrapper to be refused, got {other:?}"),
    }
}

#[test]
fn members_after_the_array_leave_its_rows_unchanged() {
    let rows = csv_of(
        "{\"meta\":{\"k\":[1,{\"z\":null}]},\"data\":[{\"a\":1},{\"a\":2}],\n \"tail\" : \"x\\\"y\" ,\"more\":[{\"b\":1}],\"last\":-1.5e3}\n",
    );
    assert_eq!(rows, "a\n1\n2\n");
}

#[test]
fn members_before_the_array_leave_its_rows_unchanged() {
    let rows = csv_of(
        "{ \"s0\":0,\"s\\u0031\":[1,2],\"s2\":{\"k\":\"v\"},\"data\":[{\"a\":1},{\"a\":2}]}",
    );
    assert_eq!(rows, "a\n1\n2\n");
}

#[test]
fn a_malformed_member_after_the_array_is_still_refused() {
    refusal_of("{\"data\":[{\"a\":1}],\"b\":01}");
    refusal_of("{\"data\":[{\"a\":1}],\"b\":[1,}");
    refusal_of("{\"data\":[{\"a\":1}],\"b\":1,}");
}

#[test]
fn a_repeated_member_after_the_array_is_still_refused() {
    let message = refusal_of("{\"data\":[{\"a\":1}],\"b\":1,\"b\":2}");
    assert!(message.contains("duplicate key 'b'"), "{message}");
}

#[test]
fn content_after_the_wrapper_is_still_refused() {
    refusal_of("{\"data\":[{\"a\":1}],\"b\":1} x");
}

#[test]
fn a_second_document_after_the_wrapper_keeps_the_json_lines_message() {
    let message = refusal_of("{\"data\":[{\"a\":1}]}\n{\"data\":[{\"a\":2}]}");
    assert!(
        message.ends_with(
            " isn't valid — expected JSON: unexpected trailing content after root JSON value at line 2, col 1. The file looks like JSON Lines (one JSON object per line); name it .jsonl or .ndjson to read it"
        ),
        "{message}"
    );
}
