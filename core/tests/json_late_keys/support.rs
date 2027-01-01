pub(super) use crate::common::options::options_for as output_options;
use iqleb_core::{convert, ConvertOptions, OutputFormat};
use serde_json::Value;
use std::path::{Path, PathBuf};

pub(super) const SAMPLE_ROWS: usize = 10_000;
pub(super) const TOTAL_ROWS: usize = SAMPLE_ROWS + 1;
pub(super) const LATE_VALUE: &str = "must-survive";
pub(super) const OLD_DESTINATION: &[u8] = b"previous conversion output";

#[derive(Clone, Copy)]
pub(super) enum JsonFixtureKind {
    Lines,
    BareArray,
    WrappedArray,
}

pub(super) fn top_level_row(index: usize) -> String {
    if index == SAMPLE_ROWS {
        format!(r#"{{"a":{index},"b":"{LATE_VALUE}"}}"#)
    } else {
        format!(r#"{{"a":{index}}}"#)
    }
}

pub(super) fn fixture_text(kind: JsonFixtureKind, row: impl Fn(usize) -> String) -> String {
    let mut text = match kind {
        JsonFixtureKind::Lines => String::new(),
        JsonFixtureKind::BareArray => String::from("["),
        JsonFixtureKind::WrappedArray => String::from(r#"{"data":["#),
    };

    for index in 0..TOTAL_ROWS {
        if index > 0 && !matches!(kind, JsonFixtureKind::Lines) {
            text.push(',');
        }
        text.push_str(&row(index));
        if matches!(kind, JsonFixtureKind::Lines) {
            text.push('\n');
        }
    }

    match kind {
        JsonFixtureKind::Lines => {}
        JsonFixtureKind::BareArray => text.push(']'),
        JsonFixtureKind::WrappedArray => text.push_str(r#"],"meta":{"rows":10001}}"#),
    }
    text
}

pub(super) fn write_fixture(
    dir: &Path,
    name: &str,
    kind: JsonFixtureKind,
    row: fn(usize) -> String,
) -> PathBuf {
    let input = dir.join(name);
    std::fs::write(&input, fixture_text(kind, row)).expect("write late-key fixture");
    input
}

pub(super) fn selected_source_rows(input: &Path, kind: JsonFixtureKind) -> Vec<Value> {
    let text = std::fs::read_to_string(input).expect("read late-key fixture");
    match kind {
        JsonFixtureKind::Lines => text
            .lines()
            .filter(|line| !line.trim().is_empty())
            .map(|line| serde_json::from_str(line).expect("fixture JSONL row is valid"))
            .collect(),
        JsonFixtureKind::BareArray => {
            serde_json::from_str(&text).expect("fixture JSON array is valid")
        }
        JsonFixtureKind::WrappedArray => {
            let document: Value =
                serde_json::from_str(&text).expect("wrapped fixture JSON is valid");
            document["data"]
                .as_array()
                .expect("wrapped fixture has a data array")
                .clone()
        }
    }
}

pub(super) fn value_at_path<'a>(record: &'a Value, path: &[&str]) -> Option<&'a Value> {
    path.iter().try_fold(record, |value, key| value.get(key))
}

pub(super) fn assert_key_and_value(record: &Value, path: &[&str], context: &str) {
    let (parents, key) = path.split_at(path.len() - 1);
    let parent = value_at_path(record, parents)
        .and_then(Value::as_object)
        .unwrap_or_else(|| panic!("{context}: parent object {parents:?} is missing"));
    assert!(
        parent.contains_key(key[0]),
        "{context}: key path {path:?} is missing from {record}"
    );
    assert_eq!(
        parent.get(key[0]),
        Some(&Value::String(LATE_VALUE.to_string())),
        "{context}: key path {path:?} has the wrong value"
    );
}

pub(super) fn output_rows(output: &Path, to: OutputFormat) -> Vec<Value> {
    let text = std::fs::read_to_string(output).expect("read JSON output");
    match to {
        OutputFormat::Json => serde_json::from_str(&text).expect("conversion output is valid JSON"),
        OutputFormat::Jsonl => text
            .lines()
            .filter(|line| !line.trim().is_empty())
            .map(|line| serde_json::from_str(line).expect("conversion output is valid JSONL"))
            .collect(),
        other => panic!("late-key fixture cannot inspect {other} output"),
    }
}

pub(super) fn assert_value_survives(expected: &Value, actual: Option<&Value>, context: &str) {
    let actual = actual.unwrap_or_else(|| panic!("{context}: missing from the converted row"));
    match expected {
        Value::Object(expected) => {
            let actual = actual
                .as_object()
                .unwrap_or_else(|| panic!("{context}: expected an object, got {actual}"));
            for (key, value) in expected {
                assert_value_survives(value, actual.get(key), &format!("{context}.{key}"));
            }
            for (key, value) in actual {
                assert!(
                    expected.contains_key(key) || value.is_null(),
                    "{context}: the converted row added '{key}' = {value}"
                );
            }
        }
        _ => assert_eq!(actual, expected, "{context}"),
    }
}

pub(super) fn assert_values_match_source(source: &[Value], converted: &[Value], context: &str) {
    assert_eq!(source.len(), converted.len(), "{context}: row count");
    for (index, (expected, actual)) in source.iter().zip(converted).enumerate() {
        assert_value_survives(
            expected,
            Some(actual),
            &format!("{context} row {}", index + 1),
        );
    }
}

pub(super) fn assert_late_key_survives(
    input: &Path,
    kind: JsonFixtureKind,
    late_path: &[&str],
    options: &ConvertOptions,
    output: &Path,
) {
    assert_late_key_at_record_survives(input, kind, late_path, options, output, TOTAL_ROWS);
}

pub(super) fn assert_late_key_at_record_survives(
    input: &Path,
    kind: JsonFixtureKind,
    late_path: &[&str],
    options: &ConvertOptions,
    output: &Path,
    late_record: usize,
) {
    let source_rows = selected_source_rows(input, kind);
    assert_eq!(source_rows.len(), TOTAL_ROWS, "fixture row count");
    assert_key_and_value(
        &source_rows[late_record - 1],
        late_path,
        &format!("source fixture row {late_record}"),
    );

    std::fs::write(output, OLD_DESTINATION).expect("write pre-existing destination");
    let report = convert(input, output, options, |_| {})
        .unwrap_or_else(|e| panic!("complete discovery represents a late key, but: {e}"));
    assert_eq!(report.rows, TOTAL_ROWS as u64, "converted row count");
    assert!(
        report.notes.iter().all(|note| !note.contains("read again")),
        "no column was widened after the fact: {:?}",
        report.notes
    );

    let converted = output_rows(output, options.to);
    assert_values_match_source(&source_rows, &converted, "conversion");
    assert_key_and_value(
        &converted[late_record - 1],
        late_path,
        &format!("converted row {late_record}"),
    );
}
