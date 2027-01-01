use std::io::Write;
use std::path::{Path, PathBuf};

use crate::common::{options::options_for, write_file};
use iqleb_core::{convert, OutputFormat};

const MAX_SCHEMA_FIELDS: usize = 4_096;
const MAX_SCHEMA_BYTES: usize = 1024 * 1024;
const MAX_RECORD_BYTES: usize = 16 * 1024 * 1024;
const INFER_SAMPLE_ROWS: usize = 10_000;

fn write_gzip_fixture(dir: &Path, name: &str, content: &str) -> PathBuf {
    let path = dir.join(name);
    let mut enc = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    enc.write_all(content.as_bytes()).expect("gzip fixture");
    std::fs::write(&path, enc.finish().expect("finish gzip")).expect("write gzip fixture");
    path
}

fn object_with_n_fields(n: usize) -> String {
    let mut s = String::from("{");
    for i in 0..n {
        if i > 0 {
            s.push(',');
        }
        s.push_str(&format!("\"f{i}\":1"));
    }
    s.push('}');
    s
}

fn object_with_one_long_field_name(name_len: usize) -> String {
    format!("{{\"{}\":1}}", "k".repeat(name_len))
}

fn object_with_nested_fanout(n: usize) -> String {
    let mut inner = String::from("{");
    for i in 0..n {
        if i > 0 {
            inner.push(',');
        }
        inner.push_str(&format!("\"k{i:06}\":1"));
    }
    inner.push('}');
    format!("{{\"meta\":{inner}}}")
}

fn object_of_total_length(total_len: usize) -> String {
    let pad = total_len - 8;
    format!("{{\"a\":\"{}\"}}", "x".repeat(pad))
}

fn assert_invalid_data(err: &iqleb_core::IqlebError, must_contain: &[&str]) {
    assert_eq!(err.kind(), "invalid-data", "{err}");
    for text in must_contain {
        assert!(
            err.to_string().contains(text),
            "expected the error to mention {text:?}: {err}"
        );
    }
}

#[test]
fn field_count_at_the_ceiling_still_converts() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "field-count-at-ceiling.json",
        format!("[{}]", object_with_n_fields(MAX_SCHEMA_FIELDS)),
    );
    let output = dir.path().join("out.jsonl");
    let report = convert(&input, &output, &options_for(OutputFormat::Jsonl), |_| {})
        .unwrap_or_else(|e| {
            panic!("exactly {MAX_SCHEMA_FIELDS} fields is at the ceiling, must convert: {e}")
        });
    assert_eq!(report.rows, 1);
}

#[test]
fn field_count_past_the_ceiling_is_rejected() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "field-count-past-ceiling.json",
        format!("[{}]", object_with_n_fields(MAX_SCHEMA_FIELDS + 1)),
    );
    let output = dir.path().join("out.jsonl");
    let err = convert(&input, &output, &options_for(OutputFormat::Jsonl), |_| {})
        .expect_err("one more field than the ceiling must be rejected");
    assert_invalid_data(&err, &["4,096", "record 1"]);
}

#[test]
fn schema_bytes_at_the_ceiling_still_converts() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "schema-bytes-at-ceiling.json",
        format!("[{}]", object_with_one_long_field_name(MAX_SCHEMA_BYTES)),
    );
    let output = dir.path().join("out.jsonl");
    let report = convert(&input, &output, &options_for(OutputFormat::Jsonl), |_| {})
        .unwrap_or_else(|e| {
            panic!("a {MAX_SCHEMA_BYTES}-byte field name is at the ceiling, must convert: {e}")
        });
    assert_eq!(report.rows, 1);
}

#[test]
fn schema_bytes_past_the_ceiling_is_rejected() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "schema-bytes-past-ceiling.json",
        format!(
            "[{}]",
            object_with_one_long_field_name(MAX_SCHEMA_BYTES + 1)
        ),
    );
    let output = dir.path().join("out.jsonl");
    let err = convert(&input, &output, &options_for(OutputFormat::Jsonl), |_| {})
        .expect_err("a field name one byte past the schema-byte ceiling must be rejected");
    assert_invalid_data(&err, &["1.0 MiB", "record 1"]);
}

#[test]
fn nested_key_fanout_inside_one_record_falls_back_to_json_text() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "nested-fanout.jsonl",
        format!("{}\n", object_with_nested_fanout(140_000)),
    );
    let output = dir.path().join("out.csv");
    let report = convert(&input, &output, &options_for(OutputFormat::Csv), |_| {})
        .expect("members past the bound make the column JSON text, not an error");
    assert_eq!(report.rows, 1);
    assert!(report.notes[0].starts_with("Changed column types: meta nested -> JSON text"));
}

#[test]
fn nested_key_fanout_across_columns_is_bounded_by_the_schema_byte_ceiling() {
    let columns = (0..40)
        .map(|c| format!("\"c{c}\":{}", object_with_nested_fanout(4_096)))
        .collect::<Vec<_>>()
        .join(",");
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "nested-columns.jsonl",
        format!("{{{columns}}}\n"),
    );
    let output = dir.path().join("out.json");
    let err = convert(&input, &output, &options_for(OutputFormat::Json), |_| {})
        .expect_err("fan-out spread over many columns must be bounded, not accepted");
    assert_invalid_data(&err, &["line 1"]);
}

#[test]
fn nested_key_fanout_under_the_ceiling_still_converts() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "nested-fanout-small.jsonl",
        format!("{}\n", object_with_nested_fanout(100)),
    );
    let output = dir.path().join("out.json");
    let report = convert(&input, &output, &options_for(OutputFormat::Json), |_| {})
        .unwrap_or_else(|e| panic!("100 nested keys is well under the ceiling: {e}"));
    assert_eq!(report.rows, 1);
}

#[test]
fn record_byte_ceiling_at_the_limit_still_converts_for_a_json_array_element() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "record-at-ceiling.json",
        format!("[{}]", object_of_total_length(MAX_RECORD_BYTES)),
    );
    let output = dir.path().join("out.jsonl");
    let report = convert(&input, &output, &options_for(OutputFormat::Jsonl), |_| {})
        .unwrap_or_else(|e| {
            panic!("a record exactly at the {MAX_RECORD_BYTES}-byte ceiling must convert: {e}")
        });
    assert_eq!(report.rows, 1);
}

#[test]
fn oversized_json_record_refusal_names_the_record_once_under_the_json_label() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "wording.json",
        format!("[{}]", object_of_total_length(MAX_RECORD_BYTES + 1)),
    );
    let output = dir.path().join("out.jsonl");
    let err = convert(&input, &output, &options_for(OutputFormat::Jsonl), |_| {}).unwrap_err();
    assert_invalid_data(
        &err,
        &["expected JSON: record 1 is larger than the 16.0 MiB safety limit"],
    );
}

#[test]
fn oversized_jsonl_line_refusal_uses_the_jsonl_label_and_names_the_line() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "wording.jsonl",
        format!("{}\n", object_of_total_length(MAX_RECORD_BYTES + 1)),
    );
    let output = dir.path().join("out.json");
    let err = convert(&input, &output, &options_for(OutputFormat::Json), |_| {}).unwrap_err();
    assert_invalid_data(
        &err,
        &["expected JSONL: line 1 is larger than the 16.0 MiB safety limit"],
    );
}

#[test]
fn record_byte_ceiling_applies_after_gzip_decompression() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_gzip_fixture(
        dir.path(),
        "line-past-ceiling.jsonl.gz",
        &format!("{}\n", object_of_total_length(MAX_RECORD_BYTES + 1)),
    );
    let output = dir.path().join("out.json");
    let err = convert(&input, &output, &options_for(OutputFormat::Json), |_| {})
        .expect_err("the ceiling must still apply to the decompressed line");
    assert_invalid_data(&err, &["16.0 MiB", "line 1"]);
}

fn manual_path_line(pad_len: usize) -> String {
    let value = format!("\"{}\"", "x".repeat(pad_len));
    let wrapped = (0..33).fold(value, |v, _| format!("[{v}]"));
    format!("{{\"a\":{wrapped}}}\n")
}

#[test]
fn record_byte_ceiling_is_enforced_past_the_sample_window_in_the_manual_decode_path() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("manual-path-past-sample.jsonl");
    let mut file = std::fs::File::create(&path).unwrap();
    for _ in 0..INFER_SAMPLE_ROWS {
        file.write_all(manual_path_line(1).as_bytes()).unwrap();
    }
    file.write_all(manual_path_line(MAX_RECORD_BYTES + 1_000).as_bytes())
        .unwrap();
    drop(file);

    let output = dir.path().join("out.json");
    let err = convert(&path, &output, &options_for(OutputFormat::Json), |_| {}).expect_err(
        "a line past the record-byte ceiling, past the sample window, must still be rejected",
    );
    // The oversized line lands inside a parallel chunk once the file crosses the chunking
    // threshold, so the reported line number is chunk-local rather than whole-file — still a
    // real source position, just not this file's global line 10,001.
    assert_invalid_data(&err, &["16.0 MiB", "line "]);
}

fn four_small_records_then_one_oversized() -> String {
    let small = r#"{"a":1}"#;
    let oversized = format!("{{\"blob\":\"{}\"}}", "x".repeat(MAX_RECORD_BYTES + 1_000));
    format!("{small},{small},{small},{small},{oversized}")
}

fn oversized_record_error(name: &str, content: &str) -> iqleb_core::IqlebError {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), name, content);
    let output = dir.path().join("out.jsonl");
    convert(&input, &output, &options_for(OutputFormat::Jsonl), |_| {})
        .expect_err("an oversized record must be rejected")
}

#[test]
fn oversized_record_in_a_bare_array_reports_its_position() {
    let err = oversized_record_error(
        "bare.json",
        &format!("[{}]", four_small_records_then_one_oversized()),
    );
    assert_invalid_data(&err, &["16.0 MiB", "record 5"]);
}

#[test]
fn oversized_record_in_a_wrapped_array_reports_its_position() {
    let err = oversized_record_error(
        "wrapped.json",
        &format!("{{\"data\":[{}]}}", four_small_records_then_one_oversized()),
    );
    assert_invalid_data(&err, &["16.0 MiB", "record 5"]);
}

#[test]
fn oversized_non_record_wrapper_member_is_named_by_its_key() {
    let meta = "x".repeat(MAX_RECORD_BYTES + 1_000);
    let err = oversized_record_error(
        "wrapped-meta.json",
        &format!("{{\"data\":[{{\"a\":1}}],\"meta\":\"{meta}\"}}"),
    );
    assert_invalid_data(
        &err,
        &["16.0 MiB", "'meta'", "safety limit", "corrupted file"],
    );
    assert!(!err.to_string().contains("record 0"), "{err}");
    assert!(!err.to_string().contains("  "), "{err}");
}

#[test]
fn oversized_wrapper_key_is_reported_as_a_key() {
    let key = "x".repeat(MAX_RECORD_BYTES + 1_000);
    let err = oversized_record_error("wrapped-key.json", &format!("{{\"{key}\":1}}"));
    assert_invalid_data(&err, &["16.0 MiB", "key"]);
    assert!(!err.to_string().contains("record 0"), "{err}");
}
