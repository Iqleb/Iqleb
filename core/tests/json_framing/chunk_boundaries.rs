use super::support::*;
use crate::common;
use common::{convert_to, inspect, write_file};
use iqleb_core::OutputFormat;

#[test]
fn a_framing_error_at_the_buffer_boundary_is_rejected() {
    for (end, next, context) in [
        (r#""}"#, r#"{"a": 2}]"#, "missing comma"),
        (r#""},"#, r#",{"a": 2}]"#, "duplicate comma"),
        (r#""}]"#, " trailing_garbage", "trailing garbage"),
    ] {
        let payload = boundary_payload(r#"[{"filler": ""#, end) + next;
        assert_conversion_rejected("chunk_split.json", payload, context);
    }
}

#[test]
fn valid_control_bare_array_with_standard_json_whitespace() {
    let dir = tempfile::tempdir().unwrap();
    let content =
        "[\r\n  {\"id\": 1, \"name\": \"alice\"},\r\n  {\"id\": 2, \"name\": \"bob\"}\r\n]\n";
    let input = write_file(dir.path(), "valid_control.json", content);
    let parquet = convert_to(&input, OutputFormat::Parquet);
    let info = inspect(&parquet);
    assert_eq!(info.row_count, Some(2));
    assert_eq!(info.columns[0].name, "id");
    assert_eq!(info.columns[1].name, "name");
    assert_eq!(info.sample[0][0], Some("1".to_string()));
    assert_eq!(info.sample[1][1], Some("bob".to_string()));
}

#[test]
fn valid_control_wrapped_array_with_metadata() {
    let dir = tempfile::tempdir().unwrap();
    let content = "{\n  \"status\": 200,\n  \"meta\": {\"total\": 2},\n  \"data\": [\n    {\"x\": 10},\n    {\"x\": 20}\n  ]\n}\n";
    let input = write_file(dir.path(), "valid_wrapped.json", content);
    let parquet = convert_to(&input, OutputFormat::Parquet);
    let info = inspect(&parquet);
    assert_eq!(info.row_count, Some(2));
    assert_eq!(info.columns[0].name, "x");
    assert_eq!(info.sample[0][0], Some("10".to_string()));
    assert_eq!(info.sample[1][0], Some("20".to_string()));
}

#[test]
fn valid_control_chunk_boundary_splits_escape_sequences() {
    let dir = tempfile::tempdir().unwrap();
    let payload = boundary_payload(r#"[{"val": ""#, "\\") + "n_tail\"}]";
    let input = write_file(dir.path(), "split_escape.json", payload);
    let parquet = convert_to(&input, OutputFormat::Parquet);
    let info = inspect(&parquet);
    assert_eq!(info.row_count, Some(1));
    let expected_suffix = "\n_tail";
    let actual_val = &full_first_val(&parquet);
    assert!(
        actual_val.ends_with(expected_suffix),
        "expected value ending with {expected_suffix:?}, got {actual_val:?}"
    );
}

#[test]
fn valid_control_chunk_boundary_splits_multibyte_unicode() {
    let dir = tempfile::tempdir().unwrap();
    let prefix = r#"[{"val": ""#;
    let padding_len = DEFAULT_BUF_SIZE - 1 - prefix.len();
    let padding = "b".repeat(padding_len);

    let mut bytes = Vec::new();
    bytes.extend_from_slice(prefix.as_bytes());
    bytes.extend_from_slice(padding.as_bytes());
    assert_eq!(bytes.len(), DEFAULT_BUF_SIZE - 1);
    let crab = "🦀".as_bytes();
    bytes.push(crab[0]);
    assert_eq!(bytes.len(), DEFAULT_BUF_SIZE);
    bytes.extend_from_slice(&crab[1..]);
    bytes.extend_from_slice(b"\"}]");

    let input = write_file(dir.path(), "split_unicode.json", bytes);
    let parquet = convert_to(&input, OutputFormat::Parquet);
    let info = inspect(&parquet);
    assert_eq!(info.row_count, Some(1));
    let actual_val = &full_first_val(&parquet);
    assert!(
        actual_val.ends_with('🦀'),
        "expected value ending with '🦀', got {actual_val:?}"
    );
}

#[test]
fn valid_control_chunk_boundary_splits_number() {
    let dir = tempfile::tempdir().unwrap();
    let payload = boundary_payload(r#"[{"pad": ""#, r#"", "n": 12345"#) + "6789}]";
    let input = write_file(dir.path(), "split_number.json", payload);
    let parquet = convert_to(&input, OutputFormat::Parquet);
    let info = inspect(&parquet);
    assert_eq!(info.row_count, Some(1));
    assert_eq!(info.columns[1].name, "n");
    assert_eq!(info.sample[0][1], Some("123456789".to_string()));
}

#[test]
fn valid_control_chunk_boundary_splits_delimiters() {
    let dir = tempfile::tempdir().unwrap();
    let payload = boundary_payload(r#"[{"a": ""#, r#""}"#) + r#",{"a": "second"}]"#;
    let input = write_file(dir.path(), "split_delimiter.json", payload);
    let parquet = convert_to(&input, OutputFormat::Parquet);
    let info = inspect(&parquet);
    assert_eq!(info.row_count, Some(2));
    assert_eq!(info.sample[1][0], Some("second".to_string()));
}
