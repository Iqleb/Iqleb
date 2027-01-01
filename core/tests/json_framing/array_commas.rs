use super::support::*;

#[test]
fn an_array_with_a_missing_or_extra_comma_is_rejected() {
    assert_all_rejected(&[
        (
            "array elements separated by whitespace without comma",
            r#"[{"a": 1} {"a": 2}]"#,
        ),
        (
            "array elements without comma or whitespace separator",
            r#"[{"a": 1}{"a": 2}]"#,
        ),
        (
            "array with leading comma before first element",
            r#"[,{"a": 1}]"#,
        ),
        (
            "array with repeated comma separators between elements",
            r#"[{"a": 1},,{"a": 2}]"#,
        ),
        (
            "array with trailing comma after final element",
            r#"[{"a": 1},]"#,
        ),
        ("array with multiple trailing commas", r#"[{"a": 1},,,]"#),
    ]);
}
