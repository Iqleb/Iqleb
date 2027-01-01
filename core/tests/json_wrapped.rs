use crate::common;

use common::{inspect, write_file};
use iqleb_core::{convert, ConvertOptions, IqlebError, OutputFormat};
use std::fmt::Write as _;

#[test]
fn selects_the_data_array_and_reports_the_key() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "api.json",
        r#"{"meta": null, "errors": [], "data": [{"id": 1, "name": "a"}, {"id": 2, "name": "b"}]}"#,
    );

    let info = inspect(&input);
    assert_eq!(
        info.columns
            .iter()
            .map(|c| c.name.as_str())
            .collect::<Vec<_>>(),
        vec!["id", "name"]
    );
    assert_eq!(info.row_count, Some(2));
    assert_eq!(info.notes.len(), 1, "one advisory: {:?}", info.notes);
    assert!(
        info.notes[0].contains("'data'"),
        "note names the key: {:?}",
        info.notes
    );
}

#[test]
fn picks_the_largest_array_of_objects() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "many.json",
        r#"{"tags": ["x", "y", "z"], "small": [{"v": 1}], "big": [{"w": 1}, {"w": 2}, {"w": 3}]}"#,
    );

    let info = inspect(&input);
    assert_eq!(info.columns[0].name, "w");
    assert_eq!(info.row_count, Some(3));
    assert!(info.notes[0].contains("'big'"));
}

#[test]
fn nested_arrays_in_other_fields_are_ignored() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "nested.json",
        r#"{"config": {"items": [{"a": 1}, {"a": 2}, {"a": 3}, {"a": 4}]}, "records": [{"id": 9}]}"#,
    );

    let info = inspect(&input);
    assert_eq!(info.columns[0].name, "id");
    assert_eq!(info.row_count, Some(1));
    assert!(info.notes[0].contains("'records'"));
}

#[test]
fn structural_chars_inside_other_fields_do_not_confuse_detection() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "tricky.json",
        r#"{"note": "weird ] } , [ { chars", "data": [{"ok": true}]}"#,
    );

    let info = inspect(&input);
    assert_eq!(info.columns[0].name, "ok");
    assert_eq!(info.row_count, Some(1));
    assert!(info.notes[0].contains("'data'"));
}

#[test]
fn object_with_no_array_of_objects_is_an_error() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "flat.json",
        r#"{"meta": {"a": 1}, "tags": "x"}"#,
    );

    let err = iqleb_core::inspect(&input, None).unwrap_err();
    match &err {
        IqlebError::InvalidData { detail, .. } => {
            let detail = detail.to_string();
            assert!(detail.contains("no array of objects"), "detail: {detail}")
        }
        other => panic!("expected InvalidData, got {other}"),
    }
}

#[test]
fn plain_top_level_array_still_reads_with_no_note() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "plain.json", r#"[{"a": 1}, {"a": 2}]"#);

    let info = inspect(&input);
    assert_eq!(info.row_count, Some(2));
    assert!(
        info.notes.is_empty(),
        "no note for a bare array: {:?}",
        info.notes
    );
}

#[test]
fn wrapped_array_converts_end_to_end() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "api.json",
        r#"{"data": [{"id": 1, "name": "a"}, {"id": 2, "name": "b"}], "meta": {"total": 2}}"#,
    );

    let output = dir.path().join("api.jsonl");
    let options = ConvertOptions {
        to: OutputFormat::Jsonl,
        ..Default::default()
    };
    let report = convert(&input, &output, &options, |_| {}).unwrap();
    assert_eq!(report.rows, 2);
    assert!(report.notes.iter().any(|n| n.contains("'data'")));

    let text = std::fs::read_to_string(&output).unwrap();
    assert_eq!(
        text,
        "{\"id\":1,\"name\":\"a\"}\n{\"id\":2,\"name\":\"b\"}\n"
    );
}

#[test]
fn wrapped_array_also_settles_a_late_type_conflict_during_discovery() {
    const ROWS: usize = 10_001;
    let dir = tempfile::tempdir().unwrap();
    let mut text = String::from(r#"{"data": ["#);
    for i in 0..ROWS {
        if i > 0 {
            text.push(',');
        }
        if i == ROWS - 1 {
            write!(text, r#"{{"id": "past-the-sample"}}"#).unwrap();
        } else {
            write!(text, r#"{{"id": {i}}}"#).unwrap();
        }
    }
    text.push_str("], \"meta\": null}");
    let input = write_file(dir.path(), "big.json", text);

    let output = dir.path().join("big.parquet");
    let report = convert(&input, &output, &ConvertOptions::default(), |_| {}).unwrap();
    assert_eq!(report.rows, ROWS as u64);
    assert_eq!(
        report.notes.len(),
        1,
        "only the wrapper note: discovery settles the type before anything is written: {:?}",
        report.notes
    );
    assert!(report.notes[0].contains("'data'"), "the note is the key");
    assert_eq!(
        inspect(&output).columns[0].ui_type.to_string(),
        "string",
        "the column the whole array agrees on"
    );
}

fn assert_empty_input(name: &str, text: &str) {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), name, text);
    let err = iqleb_core::inspect(&input, None).unwrap_err();
    assert!(matches!(err, IqlebError::EmptyInput { .. }), "got: {err}");
}

#[test]
fn zero_byte_json_is_empty_input() {
    assert_empty_input("empty.json", "");
}

#[test]
fn blank_json_is_empty_input() {
    assert_empty_input("blank.json", "  \n");
}

#[test]
fn object_with_only_empty_arrays_is_empty_input() {
    assert_empty_input("page.json", r#"{"results": [], "next": null}"#);
    assert_empty_input("two.json", r#"{"data": [], "errors": []}"#);
}

#[test]
fn object_with_empty_and_scalar_arrays_stays_invalid() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "mixed.json", r#"{"a": [], "tags": ["x"]}"#);
    let err = iqleb_core::inspect(&input, None).unwrap_err();
    assert!(matches!(err, IqlebError::InvalidData { .. }), "got: {err}");
}

const OVER_RECORD_LIMIT: usize = 17 * 1024 * 1024;

fn assert_inspects_and_converts_two_rows(name: &str, text: &str) {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), name, text);
    assert_eq!(inspect(&input).row_count, Some(2));
    let output = dir.path().join("out.jsonl");
    let options = ConvertOptions {
        to: OutputFormat::Jsonl,
        ..Default::default()
    };
    assert_eq!(convert(&input, &output, &options, |_| {}).unwrap().rows, 2);
    assert_eq!(
        std::fs::read_to_string(&output).unwrap(),
        "{\"a\":1}\n{\"a\":2}\n"
    );
}

fn assert_refused_the_same_way_by_inspect_and_convert(name: &str, text: &str) -> String {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), name, text);
    let inspected = iqleb_core::inspect(&input, None).unwrap_err().to_string();
    let output = dir.path().join("out.jsonl");
    let converted = convert(&input, &output, &ConvertOptions::default(), |_| {})
        .unwrap_err()
        .to_string();
    assert_eq!(inspected, converted);
    converted
}

#[test]
fn skipped_number_array_over_the_record_limit_after_the_data_array_converts() {
    let nums = vec!["1"; OVER_RECORD_LIMIT / 2].join(",");
    assert_inspects_and_converts_two_rows(
        "tail.json",
        &format!(r#"{{"data":[{{"a":1}},{{"a":2}}],"nums":[{nums}],"z":1}}"#),
    );
}

#[test]
fn skipped_number_array_over_the_record_limit_before_the_data_array_converts() {
    let nums = vec!["1"; OVER_RECORD_LIMIT / 2].join(",");
    assert_inspects_and_converts_two_rows(
        "head.json",
        &format!(r#"{{"nums":[{nums}],"data":[{{"a":1}},{{"a":2}}]}}"#),
    );
}

#[test]
fn skipped_object_array_over_the_record_limit_in_total_converts() {
    let blob = "x".repeat(OVER_RECORD_LIMIT / 40);
    let other = vec![format!(r#"{{"b":"{blob}"}}"#); 41].join(",");
    let data = vec![r#"{"a":1}"#; 42].join(",");
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "sibling.json",
        format!(r#"{{"data":[{data}],"other":[{other}]}}"#),
    );
    assert_eq!(inspect(&input).row_count, Some(42));
    let output = dir.path().join("out.jsonl");
    let options = ConvertOptions {
        to: OutputFormat::Jsonl,
        ..Default::default()
    };
    assert_eq!(convert(&input, &output, &options, |_| {}).unwrap().rows, 42);
}

#[test]
fn wrapper_member_name_with_a_lone_surrogate_gets_the_record_key_message() {
    let message = assert_refused_the_same_way_by_inspect_and_convert(
        "key.json",
        r#"{"data":[{"a":1}],"\ud800":1}"#,
    );
    assert!(
        message.contains("unpaired UTF-16 surrogate escape `\\ud800`")
            && message.contains("line 1, col"),
        "{message}"
    );
}

fn assert_refusal_names(name: &str, text: &str, expected: &str) {
    let message = assert_refused_the_same_way_by_inspect_and_convert(name, text);
    assert!(message.contains(expected), "{message}");
}

#[test]
fn refusal_names_the_record_and_kind_of_each_non_object_item() {
    for (item, kind) in [
        ("null", "null"),
        ("7", "a number"),
        ("\"x\"", "a string"),
        ("[1]", "an array"),
        ("true", "a boolean"),
    ] {
        assert_refusal_names(
            "kind.json",
            &format!(r#"{{"results":[{{"id":1}},{item},{{"id":3}}],"total":3}}"#),
            &format!(
                "the array under key 'results' holds {kind} at record 2 rather than an object"
            ),
        );
    }
}

#[test]
fn refusal_names_the_first_bad_item_whether_first_middle_or_last() {
    for (items, record) in [
        (r#"null,{"a":1},{"a":2}"#, 1),
        (r#"{"a":1},null,{"a":2}"#, 2),
        (r#"{"a":1},{"a":2},null"#, 3),
        (r#"{"a":1},5,{"a":2},null"#, 2),
    ] {
        assert_refusal_names(
            "position.json",
            &format!(r#"{{"results":[{items}]}}"#),
            &format!(
                "holds {} at record {record} rather than an object",
                if items.contains('5') {
                    "a number"
                } else {
                    "null"
                }
            ),
        );
    }
}

#[test]
fn refusal_names_the_largest_mixed_array_and_its_first_bad_record() {
    assert_refusal_names(
        "two.json",
        r#"{"a":[1,{"b":1}],"c":[{"d":1},{"d":2},"x",{"d":3},null]}"#,
        "the array under key 'c' holds a string at record 3 rather than an object",
    );
}

#[test]
fn all_objects_array_beside_a_larger_mixed_one_still_converts() {
    for bad in ["null", "1"] {
        assert_inspects_and_converts_two_rows(
            &format!("beside-{bad}.json"),
            &format!(
                r#"{{"data":[{{"a":1}},{{"a":2}}],"other":[{bad},{{"b":1}},{{"b":2}},{{"b":3}}]}}"#
            ),
        );
    }
}

#[test]
fn bare_top_level_array_keeps_its_record_message() {
    assert_refusal_names(
        "bare.json",
        r#"[{"id":1},7,{"id":3}]"#,
        "record 2 is a number rather than an object",
    );
}

#[test]
fn refusal_names_the_array_and_first_item_when_no_array_holds_an_object() {
    for (text, expected) in [
        (
            r#"{"c":["x","y","z"]}"#,
            "the array under key 'c' holds a string at record 1 rather than an object",
        ),
        (
            r#"{"results":[1,2],"other":[3]}"#,
            "the array under key 'results' holds a number at record 1 rather than an object",
        ),
        (
            r#"{"results":[[1],[2]]}"#,
            "the array under key 'results' holds an array at record 1 rather than an object",
        ),
        (
            r#"{"c":[null,1]}"#,
            "the array under key 'c' holds null at record 1 rather than an object",
        ),
        (
            r#"{"c":[true,false]}"#,
            "the array under key 'c' holds a boolean at record 1 rather than an object",
        ),
        (
            r#"{"meta":{"a":1},"tags":["x","y"]}"#,
            "the array under key 'tags' holds a string at record 1 rather than an object",
        ),
    ] {
        assert_refusal_names("scalars.json", text, expected);
    }
}

#[test]
fn refusal_names_the_larger_array_when_no_array_holds_an_object() {
    assert_refusal_names(
        "larger.json",
        r#"{"a":[1,2],"b":[[1],[2],[3]]}"#,
        "the array under key 'b' holds an array at record 1 rather than an object",
    );
    assert_refusal_names(
        "larger-first.json",
        r#"{"a":[1,2,3],"b":[[1],[2]]}"#,
        "the array under key 'a' holds a number at record 1 rather than an object",
    );
}

#[test]
fn refusal_prefers_the_first_array_among_equally_large_ones_without_objects() {
    assert_refusal_names(
        "tie.json",
        r#"{"a":[1,2],"b":[[1],[2]]}"#,
        "the array under key 'a' holds a number at record 1 rather than an object",
    );
}

#[test]
fn refusal_without_any_array_keeps_its_wording() {
    for text in [r#"{}"#, r#"{"c":1}"#, r#"{"c":{"d":[]},"e":"x"}"#] {
        assert_refusal_names(
            "none.json",
            text,
            "the top-level object contains no array of objects",
        );
    }
}

#[test]
fn an_object_holding_only_an_empty_array_is_still_empty_input() {
    assert_empty_input("empty.json", r#"{"c":[]}"#);
}
