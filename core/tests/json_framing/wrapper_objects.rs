use super::support::*;

#[test]
fn a_malformed_wrapper_object_or_repeated_key_is_rejected() {
    assert_all_rejected(&[
        (
            "skipped wrapper member containing invalid unquoted tokens",
            r#"{"meta": {bad: @@@ unquoted invalid tokens}, "data": [{"a": 1}]}"#,
        ),
        (
            "skipped wrapper member containing malformed internal punctuation",
            r#"{"meta": {,,,"invalid":::}, "data": [{"a": 1}]}"#,
        ),
        (
            "wrapper object with missing comma between members",
            r#"{"meta": 1 "data": [{"a": 1}]}"#,
        ),
        (
            "wrapper object with duplicate comma separators",
            r#"{"meta": 1,, "data": [{"a": 1}]}"#,
        ),
        (
            "wrapper object with leading comma before first member",
            r#"{, "data": [{"a": 1}]}"#,
        ),
        (
            "wrapper object with trailing comma after final member",
            r#"{"data": [{"a": 1}],}"#,
        ),
        (
            "trailing text after wrapper object closing brace '}'",
            r#"{"data": [{"a": 1}]} trailing_garbage"#,
        ),
        (
            "row object contains duplicate key 'a'",
            r#"[{"a": 1, "a": 2}]"#,
        ),
        (
            "wrapper object contains duplicate member key 'data'",
            r#"{"data": [{"a": 1}], "data": [{"a": 2}]}"#,
        ),
    ]);
}

#[test]
fn corrupt_wrapper_value_reports_one_position() {
    assert_rejected_at(
        "corrupt_wrapper_line_3.json",
        "{\n\"meta\":\n@@@,\n\"data\": [{\"a\": 1}]\n}",
        "corrupt skipped wrapper value on line 3",
        "at line 3,",
    );
}
