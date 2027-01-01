use super::support::*;

#[test]
fn content_after_the_root_array_is_rejected() {
    assert_all_rejected(&[
        (
            "arbitrary non-whitespace text after root array closure",
            r#"[{"a": 1}] trailing_garbage"#,
        ),
        (
            "extra closing bracket after root array closure",
            r#"[{"a": 1}] ]"#,
        ),
        (
            "trailing commas after root array closure",
            r#"[{"a": 1}] ,,, "#,
        ),
        (
            "second JSON value after root array closure",
            r#"[{"a": 1}] {"extra": 2}"#,
        ),
        (
            "trailing numeric literal after root array closure",
            r#"[{"a": 1}] 0"#,
        ),
    ]);
}
