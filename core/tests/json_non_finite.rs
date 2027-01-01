use std::path::Path;

use iqleb_core::{inspect, IqlebError};

use crate::common::{
    error_fields::{convert_error, tag},
    write_file,
};

const FIX: &str = "write null instead, or pass allow_nan=False to Python's json.dumps";

fn refusal_of(path: &Path) -> (IqlebError, IqlebError) {
    let converted = convert_error(path);
    let inspected = inspect(path, None).expect_err("inspect must refuse it too");
    (converted, inspected)
}

fn assert_named(path: &Path, expected: &str, token: &str, line: usize, col: usize) {
    let (converted, inspected) = refusal_of(path);
    for error in [converted, inspected] {
        assert_eq!(error.kind(), "invalid-data", "{error}");
        assert_eq!(tag(&error).as_deref(), Some(expected), "{error}");
        let message = error.to_string();
        assert!(
            message.contains(&format!("`{token}`")) && message.contains(FIX),
            "{message}"
        );
        assert!(
            message.contains(&format!("line {line}, col {col}")),
            "{message}"
        );
    }
}

#[test]
fn jsonl_names_a_top_level_token() {
    let dir = tempfile::tempdir().unwrap();
    for (token, col) in [("NaN", 20), ("Infinity", 20), ("-Infinity", 20)] {
        let body = format!("{{\"id\": 1, \"score\": 0.5}}\n{{\"id\": 2, \"score\": {token}}}\n");
        let path = write_file(dir.path(), "scores.jsonl", body);
        assert_named(&path, "jsonl-line-not-json", token, 2, col);
    }
}

#[test]
fn jsonl_names_a_token_inside_a_list() {
    let dir = tempfile::tempdir().unwrap();
    for token in ["NaN", "Infinity", "-Infinity"] {
        let path = write_file(
            dir.path(),
            "lists.jsonl",
            format!("{{\"id\": 1, \"v\": [1.0, {token}]}}\n"),
        );
        assert_named(&path, "jsonl-line-not-json", token, 1, 22);
    }
}

#[test]
fn json_array_names_a_top_level_token() {
    let dir = tempfile::tempdir().unwrap();
    for token in ["NaN", "Infinity", "-Infinity"] {
        let path = write_file(
            dir.path(),
            "scores.json",
            format!("[{{\"id\": 1, \"score\": 0.5}}, {{\"id\": 2, \"score\": {token}}}]"),
        );
        assert_named(&path, "json-refused", token, 1, 46);
    }
}

#[test]
fn json_array_names_a_token_inside_a_list() {
    let dir = tempfile::tempdir().unwrap();
    for token in ["NaN", "Infinity", "-Infinity"] {
        let path = write_file(
            dir.path(),
            "lists.json",
            format!("[\n{{\"id\": 1, \"v\": [1.0, {token}]}}\n]"),
        );
        assert_named(&path, "json-refused", token, 2, 22);
    }
}

#[test]
fn a_string_spelled_nan_still_parses() {
    let dir = tempfile::tempdir().unwrap();
    let path = write_file(dir.path(), "ok.jsonl", "{\"v\": \"NaN\"}\n");
    inspect(&path, None).expect("a string is a string");
    let path = write_file(dir.path(), "ok.json", "[{\"v\": \"-Infinity\"}]");
    inspect(&path, None).expect("a string is a string");
}

#[test]
fn other_expected_value_errors_are_refused_as_damaged() {
    let dir = tempfile::tempdir().unwrap();
    for (name, body) in [
        ("a.jsonl", "{\"a\": }\n"),
        ("b.jsonl", "{\"a\": NaNx}\n"),
        ("a.json", "[{\"a\": }]"),
        ("b.json", "[{\"a\": Infinityx}]"),
    ] {
        let path = write_file(dir.path(), name, body);
        let (converted, _) = refusal_of(&path);
        let message = converted.to_string();
        assert!(message.contains("damaged or not valid"), "{message}");
        assert!(!message.contains(FIX), "{message}");
    }
}
