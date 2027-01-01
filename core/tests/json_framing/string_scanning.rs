use super::support::*;
use crate::common;
use common::{convert_to, inspect, write_file};
use iqleb_core::OutputFormat;

// Category H: rationale in docs/engineering/json-adapter-paths.md
fn one_value(input_name: &str, payload: impl AsRef<[u8]>) -> String {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), input_name, payload);
    let parquet = convert_to(&input, OutputFormat::Parquet);
    let info = inspect(&parquet);
    assert_eq!(info.row_count, Some(1));
    full_first_val(&parquet)
}

#[test]
fn escaped_quote_inside_a_string_does_not_end_the_element() {
    let value = one_value("escaped_quote.json", r#"[{"val": "a\"b,c}]d"}]"#);
    assert_eq!(value, r#"a"b,c}]d"#);
}

#[test]
fn escaped_backslash_before_a_quote_still_ends_the_string() {
    let value = one_value("escaped_backslash.json", r#"[{"val": "trailing\\"}]"#);
    assert_eq!(value, r"trailing\");
}

#[test]
fn escaped_backslash_before_a_quote_at_the_buffer_boundary_still_ends_the_string() {
    let payload = boundary_payload(r#"[{"val": ""#, r"\\") + r#""}]"#;
    let value = one_value("escaped_backslash_boundary.json", payload);
    assert!(
        value.ends_with(r"x\"),
        "expected a value ending in a single backslash, got {value:?}"
    );
}

#[test]
fn escaped_quote_at_the_buffer_boundary_does_not_end_the_string() {
    let payload = boundary_payload(r#"[{"val": ""#, r#"\""#) + r#"tail"}]"#;
    let value = one_value("escaped_quote_boundary.json", payload);
    assert!(
        value.ends_with("\"tail"),
        "expected an escaped quote kept inside the value, got {value:?}"
    );
}

#[test]
fn structural_bytes_inside_a_string_do_not_change_element_depth() {
    let dir = tempfile::tempdir().unwrap();
    let content = r#"[{"val": "{[,]}"}, {"val": "}]"}, {"val": "plain"}]"#;
    let input = write_file(dir.path(), "structural_in_string.json", content);
    let parquet = convert_to(&input, OutputFormat::Parquet);
    let info = inspect(&parquet);
    assert_eq!(info.row_count, Some(3));
    assert_eq!(info.sample[0][0], Some("{[,]}".to_string()));
    assert_eq!(info.sample[1][0], Some("}]".to_string()));
    assert_eq!(info.sample[2][0], Some("plain".to_string()));
}

#[test]
fn a_closing_brace_inside_a_string_at_the_buffer_boundary_does_not_close_the_element() {
    let payload = boundary_payload(r#"[{"val": ""#, "x") + r#"}]tail"}, {"val": "second"}]"#;
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "brace_in_string_boundary.json", payload);
    let parquet = convert_to(&input, OutputFormat::Parquet);
    let info = inspect(&parquet);
    assert_eq!(info.row_count, Some(2));
    assert_eq!(info.sample[1][0], Some("second".to_string()));
    let first = full_first_val(&parquet);
    assert!(
        first.ends_with("x}]tail"),
        "expected the braces kept inside the value, got {first:?}"
    );
}

#[test]
fn nested_depth_is_tracked_across_a_buffer_refill() {
    let depth = 40;
    let opening = "[".repeat(depth);
    let closing = "]".repeat(depth);
    let prefix = r#"[{"pad": "#;
    let padding_len = DEFAULT_BUF_SIZE - prefix.len() - opening.len() - 3;
    let payload = format!(
        "{prefix}\"{}\", \"val\": {opening}1{closing}}}]",
        "q".repeat(padding_len)
    );
    assert!(payload.len() > DEFAULT_BUF_SIZE);

    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "deep_across_boundary.json", payload);
    let jsonl = convert_to(&input, OutputFormat::Jsonl);
    let produced = std::fs::read_to_string(&jsonl).expect("read jsonl output");
    assert!(
        produced.contains(&format!("{opening}1{closing}")),
        "expected the nested value to survive the refill, got {produced}"
    );
}

#[test]
fn an_element_larger_than_the_buffer_keeps_its_strings_and_braces() {
    let mut payload = String::from("[{");
    let mut expected = 0usize;
    while payload.len() < DEFAULT_BUF_SIZE * 3 {
        if expected > 0 {
            payload.push(',');
        }
        payload.push_str(&format!(r#""k{expected}": "v{{{expected}}}[,]""#));
        expected += 1;
    }
    payload.push_str("}]");

    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "multi_buffer_element.json", payload);
    let parquet = convert_to(&input, OutputFormat::Parquet);
    let info = inspect(&parquet);
    assert_eq!(info.row_count, Some(1));
    assert_eq!(info.columns.len(), expected);
    assert_eq!(info.sample[0][0], Some("v{0}[,]".to_string()));
    assert_eq!(
        info.sample[0][expected - 1],
        Some(format!("v{{{}}}[,]", expected - 1))
    );
}

#[test]
fn an_unterminated_string_spanning_the_buffer_boundary_is_rejected() {
    let payload = boundary_payload(r#"[{"val": ""#, "x") + "still open";
    assert_conversion_rejected(
        "unterminated_string_boundary.json",
        payload,
        "string left open past the 8192-byte buffer boundary",
    );
}

#[test]
fn an_unclosed_nested_element_spanning_the_buffer_boundary_is_rejected() {
    let payload = boundary_payload(r#"[{"val": [1, 2, ""#, "x") + r#"", 3"#;
    assert_conversion_rejected(
        "unclosed_nested_boundary.json",
        payload,
        "nested array left open past the 8192-byte buffer boundary",
    );
}
