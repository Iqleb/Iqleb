use crate::common;

use common::write_file;
use iqleb_core::{convert, ConvertOptions, OutputFormat};
use std::path::Path;

const EMPTY_OBJECTS: &str =
    "{\"id\":1,\"o\":{}}\n{\"id\":2,\"o\":{\"k\":1}}\n{\"id\":3,\"o\":{\"k\":null}}\n";
const TAGS: &str = "{\"id\":1,\"tags\":[{\"a\":1}]}\n{\"id\":2,\"tags\":[{\"b\":2}]}\n";
const MEMBERS: &str = "{\"id\":1,\"o\":{\"a\":1}}\n{\"id\":2,\"o\":{\"b\":2}}\n";
const REORDERED: &str = "{\"id\":1,\"o\":{\"a\":1,\"b\":2}}\n{\"id\":2,\"o\":{\"b\":3,\"a\":4}}\n";
const NULL_MEMBER: &str = "{\"id\":1,\"o\":{\"k\":1}}\n{\"id\":2,\"o\":{\"k\":null}}\n";
const DEEP: &str = "{\"id\":1,\"o\":{\"p\":{\"a\":1}}}\n{\"id\":2,\"o\":{\"p\":{\"b\":2}}}\n";
const IN_ONE_LIST: &str = "{\"id\":1,\"tags\":[{\"a\":1},{\"b\":2}]}\n";

fn as_json_array(lines: &str) -> String {
    format!("[{}]", lines.trim_end().replace('\n', ","))
}

fn notes_for(name: &str, content: &str, to: OutputFormat) -> Vec<String> {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), name, content);
    convert_notes(&input, to)
}

fn convert_notes(input: &Path, to: OutputFormat) -> Vec<String> {
    let output = input.with_extension(format!("out.{}", to.extension()));
    let options = ConvertOptions {
        to,
        ..Default::default()
    };
    convert(input, &output, &options, |_| {})
        .expect("conversion should succeed")
        .notes
}

fn member_note(column: &str) -> String {
    format!("Lost detail in columns: {column} nested -> members missing from some objects are written as null")
}

fn both_inputs(lines: &str) -> [(&'static str, String); 2] {
    [
        ("members.jsonl", lines.to_string()),
        ("members.json", as_json_array(lines)),
    ]
}

#[test]
fn an_empty_object_beside_one_with_a_member_is_noted() {
    for (name, content) in both_inputs(EMPTY_OBJECTS) {
        for to in [OutputFormat::Csv, OutputFormat::Xlsx, OutputFormat::Parquet] {
            assert_eq!(
                notes_for(name, &content, to),
                [member_note("o")],
                "{name} {to:?}"
            );
        }
    }
}

#[test]
fn objects_in_lists_with_different_members_are_noted() {
    for (name, content) in both_inputs(TAGS) {
        assert_eq!(
            notes_for(name, &content, OutputFormat::Csv),
            [member_note("tags")],
            "{name}"
        );
    }
}

#[test]
fn objects_in_one_list_with_different_members_are_noted() {
    for (name, content) in both_inputs(IN_ONE_LIST) {
        assert_eq!(
            notes_for(name, &content, OutputFormat::Csv),
            [member_note("tags")],
            "{name}"
        );
    }
}

#[test]
fn objects_with_different_members_in_a_json_array_are_noted() {
    let content = "[{\"id\":1,\"o\":{\"a\":1}},{\"id\":2,\"o\":{\"b\":2}}]";
    assert_eq!(
        notes_for("members.json", content, OutputFormat::Jsonl),
        [member_note("o")]
    );
}

#[test]
fn a_wrapper_object_with_different_members_is_noted() {
    let content = format!("{{\"rows\":{}}}", as_json_array(MEMBERS));
    let notes = notes_for("wrapped.json", &content, OutputFormat::Csv);
    assert!(
        notes.iter().any(|note| note.ends_with(&member_note("o"))),
        "{notes:?}"
    );
}

#[test]
fn nested_objects_with_different_members_name_the_outer_column_once() {
    for (name, content) in both_inputs(DEEP) {
        assert_eq!(
            notes_for(name, &content, OutputFormat::Csv),
            [member_note("o")],
            "{name}"
        );
    }
}

#[test]
fn a_member_first_seen_after_the_sample_is_noted() {
    let mut content = "{\"id\":1,\"o\":{\"a\":1}}\n".repeat(10_050);
    content.push_str("{\"id\":2,\"o\":{\"a\":1,\"b\":2}}\n");
    for (name, content) in both_inputs(&content) {
        assert_eq!(
            notes_for(name, &content, OutputFormat::Csv),
            [member_note("o")],
            "{name}"
        );
    }
}

#[test]
fn the_same_members_in_any_order_are_not_noted() {
    for (name, content) in both_inputs(REORDERED) {
        assert!(
            notes_for(name, &content, OutputFormat::Csv).is_empty(),
            "{name}"
        );
    }
}

#[test]
fn a_null_member_is_not_a_missing_member() {
    for (name, content) in both_inputs(NULL_MEMBER) {
        assert!(
            notes_for(name, &content, OutputFormat::Csv).is_empty(),
            "{name}"
        );
    }
}
