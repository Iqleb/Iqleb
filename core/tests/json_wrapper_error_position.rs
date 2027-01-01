use crate::common::error_fields::{field_text as field, refuse};
use iqleb_core::{IqlebError, OutputFormat};

fn refusal(body: &str) -> IqlebError {
    let dir = tempfile::tempdir().unwrap();
    refuse(
        dir.path(),
        "wrapped.json",
        body.as_bytes(),
        OutputFormat::Csv,
    )
}

fn assert_located(body: &str, tag: &str, sentence: &str, line: usize, col: usize) {
    let error = refusal(body);
    let message = error.to_string();
    assert!(
        message.ends_with(&format!("{sentence} at line {line}, col {col}")),
        "{message}"
    );
    assert_eq!(field(&error, "detailTag"), tag, "{message}");
    assert_eq!(field(&error, "line"), line.to_string(), "{message}");
    assert_eq!(field(&error, "col"), col.to_string(), "{message}");
}

const COLON: (&str, &str) = ("json-expected-colon", "expected ':' after an object key");
const STRING_KEY: (&str, &str) = (
    "json-expected-string-key",
    "expected a string key in the object",
);
const VALUE: (&str, &str) = ("json-expected-value", "expected a value");
const BAD_KEY: (&str, &str) = ("json-invalid-object-key", "invalid object key");

fn padding(records: usize) -> String {
    (0..records)
        .map(|i| format!("{{\"a\":{i},\"b\":\"xxxxxxxxxxxxxxxxxxxx\"}}"))
        .collect::<Vec<_>>()
        .join(",")
}

#[test]
fn a_missing_colon_after_a_later_wrapper_key_is_located() {
    assert_located("{\"data\":[{\"a\":1}], \"x\" 5}", COLON.0, COLON.1, 1, 24);
}

#[test]
fn a_missing_colon_after_the_first_wrapper_key_is_located() {
    assert_located("{\"data\" [{\"a\":1}]}", COLON.0, COLON.1, 1, 9);
}

#[test]
fn a_missing_colon_after_the_target_key_is_located() {
    assert_located("{\"x\":1,\"data\" [{\"a\":1}]}", COLON.0, COLON.1, 1, 15);
}

#[test]
fn a_non_string_wrapper_key_is_located() {
    assert_located("{5:[{\"a\":1}]}", STRING_KEY.0, STRING_KEY.1, 1, 2);
}

#[test]
fn a_non_string_wrapper_key_after_a_comma_is_located() {
    assert_located(
        "{\"data\":[{\"a\":1}],5:1}",
        STRING_KEY.0,
        STRING_KEY.1,
        1,
        19,
    );
}

#[test]
fn a_wrapper_member_without_a_value_is_located() {
    assert_located("{\"data\":[{\"a\":1}],\"x\":}", VALUE.0, VALUE.1, 1, 23);
}

#[test]
fn a_wrapper_member_cut_off_before_its_value_is_located() {
    assert_located("{\"data\":[{\"a\":1}],\"x\":", VALUE.0, VALUE.1, 1, 23);
}

#[test]
fn a_stray_closer_as_a_wrapper_member_value_is_located() {
    assert_located("{\"data\":[{\"a\":1}],\"x\":]}", VALUE.0, VALUE.1, 1, 23);
}

#[test]
fn an_invalid_escape_in_a_wrapper_key_is_located_at_the_key() {
    assert_located(
        "{\"\\u00zz\":1,\"a\":[{\"x\":1}]}",
        BAD_KEY.0,
        BAD_KEY.1,
        1,
        2,
    );
}

#[test]
fn a_wrapper_error_on_a_later_line_counts_newlines() {
    assert_located(
        "{\n  \"data\": [{\"a\":1}],\r\n  \"x\" 5\n}",
        COLON.0,
        COLON.1,
        3,
        7,
    );
}

#[test]
fn a_wrapper_error_after_multibyte_text_counts_bytes_like_its_neighbours() {
    let neighbour = refusal("{\"é\":\"ééé\",\"data\":[{\"a\":1}],}").to_string();
    assert!(neighbour.ends_with("at line 1, col 33"), "{neighbour}");
    assert_located(
        "{\"é\":\"ééé\",\"data\":[{\"a\":1}],\"x\" 5}",
        COLON.0,
        COLON.1,
        1,
        37,
    );
}

#[test]
fn wrapper_errors_in_a_file_of_several_megabytes_are_located() {
    let head = format!("{{\"data\":[{}]", padding(200_000));
    assert!(head.len() > 7_000_000);
    let end = head.len();
    for (tail, tag, sentence, col) in [
        (", \"x\" 5}", COLON.0, COLON.1, end + 7),
        (",5:1}", STRING_KEY.0, STRING_KEY.1, end + 2),
        (",\"x\":}", VALUE.0, VALUE.1, end + 6),
        (",\"\\u00zz\":1}", BAD_KEY.0, BAD_KEY.1, end + 2),
    ] {
        assert_located(&format!("{head}{tail}"), tag, sentence, 1, col);
    }
}

#[test]
fn a_missing_colon_in_an_unselected_wrapper_member_before_the_data_is_located() {
    let body = format!("{{\"x\" 5,\"data\":[{}]}}", padding(1000));
    assert_located(&body, COLON.0, COLON.1, 1, 6);
}

#[test]
fn an_invalid_key_with_a_raw_newline_is_located_at_the_start_of_the_key() {
    assert_located(
        "{\"a\n\\u00zz\":1,\"data\":[{\"a\":1}]}",
        BAD_KEY.0,
        BAD_KEY.1,
        1,
        2,
    );
}
