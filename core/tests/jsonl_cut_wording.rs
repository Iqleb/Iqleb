use crate::common::error_fields::refuse;
use iqleb_core::{IqlebError, OutputFormat};

fn refusal(name: &str, body: &str) -> IqlebError {
    let dir = tempfile::tempdir().unwrap();
    let body = format!("{body}\n");
    refuse(dir.path(), name, body.as_bytes(), OutputFormat::Csv)
}

fn assert_cut(body: &str, sentence: &str) {
    let message = refusal("a.jsonl", body).to_string();
    assert!(message.contains(sentence), "{body:?}: {message}");
    assert!(
        !message.contains("EOF while parsing"),
        "{body:?}: {message}"
    );
}

#[test]
fn a_line_cut_inside_a_string_names_the_string() {
    assert_cut(
        "{\"a\":\"abc",
        "a string is not closed before the end of the line at line 1, col 9",
    );
    assert_cut(
        "{\"a\":1}\n{\"a\":\"x",
        "a string is not closed before the end of the line at line 2, col 7",
    );
    assert_cut(
        "{\"a\":\"x\ny\"}",
        "a string is not closed before the end of the line at line 1, col 7",
    );
    assert_cut(
        "{\"ab",
        "a string is not closed before the end of the line at line 1, col 4",
    );
    assert_cut(
        "{\"a\":\"x\\\"",
        "a string is not closed before the end of the line at line 1, col 9",
    );
}

#[test]
fn a_line_cut_inside_a_number_a_word_or_after_a_colon_names_what_is_unfinished() {
    assert_cut(
        "{\"a\":1.",
        "a number is not finished before the end of the line at line 1, col 7",
    );
    assert_cut(
        "{\"a\":-",
        "a number is not finished before the end of the line at line 1, col 6",
    );
    assert_cut(
        "{\"a\":1e+",
        "a number is not finished before the end of the line at line 1, col 8",
    );
    assert_cut(
        "{\"a\":tru",
        "a word such as true, false or null is not finished before the end of the line at line 1, col 8",
    );
    assert_cut(
        "{\"a\":",
        "a value is missing after the colon before the end of the line at line 1, col 5",
    );
    assert_cut(
        "{\"a\": ",
        "a value is missing after the colon before the end of the line at line 1, col 6",
    );
}

#[test]
fn a_line_cut_between_values_says_the_record_is_not_closed() {
    for body in [
        "{\"a\":1",
        "{\"a\":1,",
        "{\"a\":[1,2",
        "{\"a\":true",
        "{\"a\":{",
    ] {
        assert_cut(
            body,
            "the record is not closed before the end of the line at line 1",
        );
    }
}

#[test]
fn a_key_that_reads_like_a_sentence_does_not_change_the_sentence() {
    let message = refusal("a.jsonl", "{\"EOF while parsing a string\":1 2}").to_string();
    assert!(!message.contains("before the end of the line"), "{message}");
    let message = refusal(
        "b.jsonl",
        "{\"a string is not closed before the end of the line\":1",
    )
    .to_string();
    assert!(
        message.contains(
            "expected JSONL: the record is not closed before the end of the line at line 1"
        ),
        "{message}"
    );
}

#[test]
fn a_line_with_a_syntax_fault_keeps_its_position() {
    let message = refusal("a.jsonl", "{\"a\":1 2}").to_string();
    assert!(
        message.contains("the line is damaged or not valid JSON at line 1, col 8"),
        "{message}"
    );
}

#[test]
fn a_line_cut_after_an_out_of_range_number_names_what_is_open() {
    assert_cut(
        "{\"a\":1e400,\"b\":\"x",
        "a string is not closed before the end of the line at line 1, col 17",
    );
    assert_cut(
        "{\"a\":[-1e400],\"b\":",
        "a value is missing after the colon before the end of the line at line 1, col 18",
    );
    assert_cut(
        "{\"a\":1e400,\"b\":tru",
        "a word such as true, false or null is not finished before the end of the line at line 1, col 18",
    );
}
