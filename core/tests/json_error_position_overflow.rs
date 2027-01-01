use crate::common::error_fields::refuse;
use iqleb_core::OutputFormat;

#[test]
fn a_value_missing_at_column_one_of_a_later_line_is_refused_with_its_position() {
    let dir = tempfile::tempdir().unwrap();
    for body in ["[{\"a\":\n]", "[{\"a\":1},\n{\"a\":\n}]"] {
        let message =
            refuse(dir.path(), "cut.json", body.as_bytes(), OutputFormat::Csv).to_string();
        assert!(
            message.contains("the JSON is damaged or not valid at line")
                && message.contains(", col 1"),
            "{message}"
        );
    }
}

#[test]
fn a_non_finite_token_on_a_later_line_is_named_by_its_column_in_that_line() {
    let dir = tempfile::tempdir().unwrap();
    let message = refuse(
        dir.path(),
        "later.json",
        b"[{\"a\": 1},\n{\"a\": 2,\n\"b\": -Infinity}]",
        OutputFormat::Csv,
    )
    .to_string();
    assert!(
        message.contains("`-Infinity`") && message.contains("line 3, col 6"),
        "{message}"
    );
}
