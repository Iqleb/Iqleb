use crate::common;

use common::write_file;
use iqleb_core::{convert, ConvertOptions, OutputFormat};
use serde_json::Value;
use std::path::Path;

fn nest(depth: usize) -> String {
    let mut text = String::from("\"leaf\"");
    for level in 0..depth {
        text = if level % 2 == 0 {
            format!("{{\"k\":{text}}}")
        } else {
            format!("[{text}]")
        };
    }
    text
}

fn record(depth: usize) -> String {
    format!("{{\"id\":1,\"a\":{}}}", nest(depth))
}

fn input(dir: &Path, extension: &str, depth: usize) -> std::path::PathBuf {
    let content = if extension == "json" {
        format!("[{}]", record(depth))
    } else {
        format!("{}\n", record(depth))
    };
    write_file(dir, &format!("d.{extension}"), content)
}

fn convert_notes(path: &Path, to: OutputFormat) -> (std::path::PathBuf, Vec<String>) {
    let output = path.with_extension(format!("out.{}", to.extension()));
    let options = ConvertOptions {
        to,
        ..Default::default()
    };
    let report = convert(path, &output, &options, |_| {}).expect("conversion should succeed");
    (output, report.notes)
}

fn cell(output: &Path, extension: &str) -> Value {
    let text = std::fs::read_to_string(output).expect("read output");
    let row = if extension == "json" {
        serde_json::from_str::<Value>(&text).expect("output is JSON")[0].clone()
    } else {
        serde_json::from_str(text.lines().next().unwrap()).expect("output line is JSON")
    };
    row["a"].clone()
}

fn check(extension: &str, to: OutputFormat, depth: usize, expect_text: bool) {
    let dir = tempfile::tempdir().unwrap();
    let path = input(dir.path(), extension, depth);
    let (output, notes) = convert_notes(&path, to);
    let value = cell(&output, to.extension());
    let expected: Value = serde_json::from_str(&nest(depth)).unwrap();
    if expect_text {
        let Value::String(text) = value else {
            panic!("depth {depth} should be JSON text, got {value}");
        };
        assert_eq!(serde_json::from_str::<Value>(&text).unwrap(), expected);
        assert!(
            notes
                .iter()
                .any(|note| note.starts_with("Changed column types: a nested -> JSON text")),
            "text fallback must be noted: {notes:?}"
        );
    } else {
        assert_eq!(value, expected);
        assert!(notes.is_empty(), "{notes:?}");
    }
}

#[test]
fn jsonl_at_32_levels_stays_structured_without_a_note() {
    check("jsonl", OutputFormat::Json, 32, false);
}

#[test]
fn jsonl_at_33_levels_is_text_and_noted() {
    check("jsonl", OutputFormat::Json, 33, true);
}

#[test]
fn json_at_32_levels_stays_structured_without_a_note() {
    check("json", OutputFormat::Jsonl, 32, false);
}

#[test]
fn json_at_33_levels_is_text_and_noted() {
    check("json", OutputFormat::Jsonl, 33, true);
}

#[test]
fn jsonl_at_100_levels_is_text_and_noted() {
    check("jsonl", OutputFormat::Json, 100, true);
}

#[test]
fn a_wrapped_array_keeps_its_note_beside_the_depth_note() {
    let dir = tempfile::tempdir().unwrap();
    let path = write_file(
        dir.path(),
        "w.json",
        format!("{{\"meta\":null,\"data\":[{}]}}", record(33)),
    );
    let (_, notes) = convert_notes(&path, OutputFormat::Jsonl);
    assert_eq!(notes.len(), 1, "{notes:?}");
    assert!(notes[0].contains("'data'") && notes[0].contains("Changed column types: a "));
}

fn mixed_input(dir: &Path, extension: &str, records: &[&str]) -> std::path::PathBuf {
    let content = if extension == "json" {
        format!("[{}]", records.join(","))
    } else {
        format!("{}\n", records.join("\n"))
    };
    write_file(dir, &format!("m.{extension}"), content)
}

#[test]
fn a_nested_value_beside_a_plain_one_is_noted() {
    let note = "Changed column types: a nested -> JSON text";
    let mixes: [(&[&str], bool); 10] = [
        (&[r#"{"a":{"x":1}}"#, r#"{"a":5}"#], true),
        (&[r#"{"a":"s"}"#, r#"{"a":[1]}"#], true),
        (
            &[r#"{"a":true}"#, r#"{"a":null}"#, r#"{"a":{"x":1}}"#],
            true,
        ),
        (&[r#"{"a":{"b":{"x":1}}}"#, r#"{"a":{"b":5}}"#], true),
        (&[r#"{"a":{"x":1}}"#, r#"{"a":[2]}"#], true),
        (&[r#"{"a":{"x":1}}"#, r#"{"a":null}"#], false),
        (&[r#"{"a":5}"#, r#"{"a":"s"}"#], false),
        (&[r#"{"a":[1]}"#, r#"{"a":[2]}"#], false),
        (&[r#"{"a":{"x":1}}"#, r#"{"b":5}"#], false),
        (&[r#"{"a":{"x":1}}"#, r#"{"a":{"x":null}}"#], false),
    ];
    for extension in ["json", "jsonl"] {
        for (records, noted) in mixes {
            let dir = tempfile::tempdir().unwrap();
            let path = mixed_input(dir.path(), extension, records);
            let (_, notes) = convert_notes(&path, OutputFormat::Csv);
            let count = notes.iter().filter(|n| n.starts_with(note)).count();
            assert_eq!(
                count,
                usize::from(noted),
                "{extension} {records:?}: {notes:?}"
            );
        }
    }
}

#[test]
fn a_mixed_column_values_are_unchanged_by_its_note() {
    let dir = tempfile::tempdir().unwrap();
    let path = mixed_input(dir.path(), "jsonl", &[r#"{"a":{"x":1}}"#, r#"{"a":5}"#]);
    let (output, _) = convert_notes(&path, OutputFormat::Json);
    let written: Value = serde_json::from_str(&std::fs::read_to_string(output).unwrap()).unwrap();
    assert_eq!(written, serde_json::json!([{"a": "{\"x\":1}"}, {"a": "5"}]));
}
