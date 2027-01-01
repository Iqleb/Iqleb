use crate::common::error_fields::{refuse, tag};
use iqleb_core::{IqlebError, OutputFormat};

fn refusal(name: &str, body: &str) -> IqlebError {
    let dir = tempfile::tempdir().unwrap();
    refuse(dir.path(), name, body.as_bytes(), OutputFormat::Csv)
}

fn assert_cut(name: &str, body: &str, sentence: &str) {
    let error = refusal(name, body);
    let message = error.to_string();
    assert!(message.contains(sentence), "{body:?}: {message}");
    assert_ne!(
        tag(&error).as_deref(),
        Some("foreign"),
        "{body:?}: {message}"
    );
}

#[test]
fn a_file_cut_inside_a_string_names_the_string() {
    let sentence = "a string is not closed before the end of the file at line 1, col ";
    assert_cut("a.json", "[{\"a\":\"abc", &format!("{sentence}11"));
    assert_cut("b.json", "[{\"ab", &format!("{sentence}6"));
    assert_cut(
        "c.json",
        "{\"data\":[{\"a\":1}],\"b\":\"abc",
        &format!("{sentence}27"),
    );
    assert_cut(
        "d.json",
        "[\n{\"a\":\"abc",
        "a string is not closed before the end of the file at line 2, col 10",
    );
}

#[test]
fn a_file_cut_inside_a_number_a_word_or_after_a_colon_names_what_is_unfinished() {
    assert_cut(
        "a.json",
        "[{\"a\":1.",
        "a number is not finished before the end of the file at line 1, col 9",
    );
    assert_cut("b.json", "[{\"a\":tru", "a word such as true, false or null is not finished before the end of the file at line 1, col 10");
    assert_cut(
        "c.json",
        "[{\"a\":",
        "a value is missing after the colon before the end of the file at line 1, col 7",
    );
    assert_cut(
        "d.json",
        "[{\"a\": ",
        "a value is missing after the colon before the end of the file at line 1, col 8",
    );
}

#[test]
fn a_wrapper_cut_inside_a_member_names_what_is_unfinished() {
    for (body, sentence) in [
        ("{\"data\":[{\"a\":1}],\"b\":", "expected a value at line 1, col 23"),
        ("{\"data\":[{\"a\":1}],\"b\":[\"x", "a string is not closed before the end of the file at line 1, col 26"),
        ("{\"data\":[{\"a\":1}],\"b\":{\"c\":1.", "a number is not finished before the end of the file at line 1, col 30"),
        ("{\"data\":[{\"a\":tru", "a word such as true, false or null is not finished before the end of the file at line 1, col 18"),
    ] {
        assert_cut("a.json", body, sentence);
    }
}

#[test]
fn a_file_that_ends_between_records_keeps_the_array_sentence() {
    assert_cut(
        "a.json",
        "[{\"a\":1},{\"a\":2}",
        "the array is not closed before the end of the file",
    );
    assert_cut(
        "b.json",
        "[{\"a\":1},{\"a\":2",
        "the array is not closed before the end of the file",
    );
}

#[test]
fn a_file_cut_after_a_finished_value_or_a_comma_keeps_the_array_sentence() {
    for body in [
        "[{\"a\":true",
        "[{\"a\":null",
        "[{\"a\":1,",
        "[{\"a\":12",
        "[{\"a\":1}, ",
    ] {
        assert_cut(
            "a.json",
            body,
            "the array is not closed before the end of the file",
        );
    }
}

#[test]
fn a_file_cut_after_a_sign_or_an_exponent_sign_names_the_number() {
    for (body, col) in [("[{\"a\":-", 8), ("[{\"a\":1e+", 10), ("[{\"a\":1e", 9)] {
        let sentence =
            format!("a number is not finished before the end of the file at line 1, col {col}");
        assert_cut("a.json", body, &sentence);
    }
}

#[test]
fn a_jsonl_line_cut_short_keeps_its_line_and_column() {
    for (body, place) in [
        ("{\"a\":\"abc", "line 1, col 9"),
        ("{\"a\":1}\n{\"a\":1.", "line 2, col 7"),
        ("{\"a\":", "line 1, col 5"),
    ] {
        let message = refusal("a.jsonl", &format!("{body}\n")).to_string();
        assert!(message.contains(place), "{body:?}: {message}");
    }
}
