use crate::common::error_fields::{refuse, tag_text as tag};
use iqleb_core::{IqlebError, OutputFormat};

fn refusal(name: &str, body: &str) -> IqlebError {
    let dir = tempfile::tempdir().unwrap();
    refuse(dir.path(), name, body.as_bytes(), OutputFormat::Csv)
}

fn assert_comment(name: &str, body: &str, comment: &str, position: &str) {
    let error = refusal(name, body);
    let message = error.to_string();
    let sentence = format!("JSON has no comments; remove the {comment} comment at {position}");
    assert!(message.contains(&sentence), "{body:?}: {message}");
    assert!(!message.contains(".csv"), "{body:?}: {message}");
    assert_ne!(tag(&error), "foreign", "{body:?}: {message}");
}

#[test]
fn a_comment_at_the_top_of_a_file_is_named_without_the_delimited_text_advice() {
    assert_comment(
        "c1.json",
        "// exported 2026-10-01\n[{\"a\":1}]\n",
        "`//`",
        "line 1, col 1",
    );
    assert_comment(
        "c1.json",
        "\n  /* note */ [{\"a\":1}]",
        "`/* */`",
        "line 2, col 3",
    );
}

#[test]
fn a_comment_between_array_elements_is_named() {
    assert_comment(
        "c2.json",
        "[{\"a\":1} // last\n]\n",
        "`//`",
        "line 1, col 10",
    );
    assert_comment(
        "c3.json",
        "[{\"a\":1}, /* x */ {\"a\":2}]",
        "`/* */`",
        "line 1, col 11",
    );
}

#[test]
fn a_comment_inside_a_record_or_a_wrapper_is_named() {
    assert_comment(
        "r.json",
        "[{\"a\":1, // c\n\"b\":2}]",
        "`//`",
        "line 1, col 10",
    );
    assert_comment(
        "w.json",
        "{\"data\":[{\"a\":1}],\"b\":1 // c\n}",
        "`//`",
        "line 1, col 25",
    );
}

#[test]
fn a_comment_on_a_jsonl_line_is_named_with_its_line_and_column() {
    assert_comment(
        "a.jsonl",
        "{\"a\":1}\n{\"a\":2} // x\n",
        "`//`",
        "line 2, col 9",
    );
    assert_comment("b.jsonl", "/* c */ {\"a\":1}\n", "`/* */`", "line 1, col 1");
}

#[test]
fn a_comment_where_a_wrapper_key_or_colon_is_expected_is_named() {
    assert_comment(
        "a.json",
        "{\"data\":[{\"a\":1}], // c\n\"x\":1}",
        "`//`",
        "line 1, col 20",
    );
    assert_comment(
        "b.json",
        "{ /* c */ \"data\":[{\"a\":1}]}",
        "`/* */`",
        "line 1, col 3",
    );
    assert_comment(
        "c.json",
        "{\"data\" // c\n:[{\"a\":1}]}",
        "`//`",
        "line 1, col 9",
    );
}

#[test]
fn markup_and_prose_keep_the_delimited_text_advice() {
    for body in ["<html>", "hello world", "/ not a comment"] {
        let message = refusal("html.json", body).to_string();
        assert!(message.contains("name it .csv"), "{body:?}: {message}");
    }
}
