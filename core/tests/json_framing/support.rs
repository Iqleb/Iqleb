use crate::common;
use common::{convert_to, write_file};
use iqleb_core::{convert, ConvertOptions, IqlebError, OutputFormat};

pub(super) const DEFAULT_BUF_SIZE: usize = 8192;

fn rejection(input_name: &str, content: impl AsRef<[u8]>, context: &str) -> IqlebError {
    let dir = tempfile::tempdir().expect("tempdir");
    let input = write_file(dir.path(), input_name, content);
    let output = dir.path().join("output.parquet");
    match convert(&input, &output, &ConvertOptions::default(), |_| {}) {
        Ok(report) => panic!(
            "{context}: expected strict JSON syntax error, but conversion succeeded with {} rows",
            report.rows
        ),
        Err(err) => err,
    }
}

pub(super) fn assert_conversion_rejected(
    input_name: &str,
    content: impl AsRef<[u8]>,
    context: &str,
) {
    let err = rejection(input_name, content, context);
    assert!(
        matches!(err, IqlebError::InvalidData { .. }),
        "{context}: expected InvalidData error, got {err:?}"
    );
    let message = err.to_string();
    assert!(
        !message.contains(" column "),
        "{context}: serde's element-relative position leaked into the message: {message}"
    );
    assert!(
        message.matches(" at line ").count() <= 1,
        "{context}: expected at most one position in the message, got: {message}"
    );
}

pub(super) fn assert_all_rejected(cases: &[(&str, &str)]) {
    for (context, content) in cases {
        assert_conversion_rejected("rejected.json", content, context);
    }
}

pub(super) fn boundary_payload(prefix: &str, suffix: &str) -> String {
    let padding = "x".repeat(DEFAULT_BUF_SIZE - prefix.len() - suffix.len());
    format!("{prefix}{padding}{suffix}")
}

pub(super) fn assert_rejected_at(
    input_name: &str,
    content: impl AsRef<[u8]>,
    context: &str,
    expected_position: &str,
) {
    let message = rejection(input_name, content, context).to_string();
    assert!(
        message.contains(expected_position),
        "{context}: expected the message to locate the defect at `{expected_position}`, got: {message}"
    );
    assert!(
        !message.contains(" column "),
        "{context}: serde's element-relative position leaked into the message: {message}"
    );
    assert_eq!(
        message.matches(" at line ").count(),
        1,
        "{context}: expected exactly one position in the message, got: {message}"
    );
}

pub(super) fn full_first_val(parquet: &std::path::Path) -> String {
    let jsonl = convert_to(parquet, OutputFormat::Jsonl);
    let text = std::fs::read_to_string(jsonl).expect("read jsonl");
    let row: serde_json::Value =
        serde_json::from_str(text.lines().next().expect("first row")).expect("row json");
    row["val"].as_str().expect("val string").to_string()
}
