use crate::common;

use common::write_file;
use iqleb_core::{convert, ConvertOptions};

fn refusal(name: &str, content: &str) -> String {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), name, content);
    let output = dir.path().join("out.parquet");
    let from_convert = convert(&input, &output, &ConvertOptions::default(), |_| {})
        .expect_err("convert must refuse")
        .to_string();
    let from_inspect = iqleb_core::inspect(&input, None)
        .expect_err("inspect must refuse")
        .to_string();
    assert_eq!(from_convert, from_inspect);
    from_convert
}

fn converts(name: &str, content: &str) -> bool {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), name, content);
    let output = dir.path().join("out.parquet");
    convert(&input, &output, &ConvertOptions::default(), |_| {}).is_ok()
}

const HEDGE: &str = "; if this is a complete JSON array, name it .json to read it";

#[test]
fn a_truncated_array_is_refused_as_damaged() {
    let message = refusal("cut.jsonl", "[{\"a\":1},{\"a\":2}\n");
    assert!(
        message.contains("the line is damaged or not valid JSON"),
        "{message}"
    );
    assert!(!message.contains("looks like a JSON array"), "{message}");
}

#[test]
fn an_array_with_a_non_object_element_keeps_the_parser_message() {
    let message = refusal("mixed.jsonl", "[{\"a\":1},2]\n");
    assert!(
        message.contains("expected an object, found an array"),
        "{message}"
    );
    assert!(message.ends_with(HEDGE), "{message}");
}

#[test]
fn an_array_with_trailing_garbage_is_refused_as_damaged() {
    let message = refusal("tail.jsonl", "[{\"a\":1}]garbage\n");
    assert!(
        message.contains("the line is damaged or not valid JSON"),
        "{message}"
    );
    assert!(!message.contains("looks like a JSON array"), "{message}");
}

#[test]
fn an_empty_array_keeps_the_parser_message() {
    let message = refusal("empty.jsonl", "[]\n");
    assert!(
        message.contains("expected an object, found an array"),
        "{message}"
    );
    assert!(!message.contains("looks like a JSON array"), "{message}");
}

#[test]
fn a_complete_array_is_refused_as_damaged_with_the_hedged_hint() {
    let message = refusal("pretty.jsonl", "[\n  {\"a\":1}\n]\n");
    assert!(
        message.contains("the line is damaged or not valid JSON"),
        "{message}"
    );
    assert!(message.ends_with(HEDGE), "{message}");
    assert!(converts("pretty.json", "[\n  {\"a\":1}\n]\n"));
}

#[test]
fn leading_blank_lines_before_the_array_still_get_the_hint() {
    let message = refusal("blank.jsonl", "\n\n[\n  {\"a\":1}\n]\n");
    assert!(message.ends_with(HEDGE), "{message}");
}

#[test]
fn an_array_that_opens_past_the_first_4_kib_gets_no_hint() {
    let content = format!("{}[\n  {{\"a\":1}}\n]\n", "\n".repeat(5000));
    let message = refusal("late.jsonl", &content);
    assert!(!message.contains("complete JSON array"), "{message}");
}

#[test]
fn an_array_that_opens_inside_the_first_4_kib_gets_the_hint() {
    let content = format!("{}[\n  {{\"a\":1}}\n]\n", "\n".repeat(4000));
    let message = refusal("early.jsonl", &content);
    assert!(message.ends_with(HEDGE), "{message}");
}
