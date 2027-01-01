use crate::common::error_fields::refuse;
use iqleb_core::OutputFormat;

fn assert_at(body: &str, position: &str) {
    let dir = tempfile::tempdir().unwrap();
    let message = refuse(dir.path(), "w.json", body.as_bytes(), OutputFormat::Csv).to_string();
    assert!(message.ends_with(position), "{body:?}: {message}");
}

#[test]
fn a_tab_in_a_wrapper_member_string_is_reported_at_its_own_column() {
    assert_at(
        "{\"data\":[{\"a\":1}],\n\"b\":\"x\ty\"}",
        "at line 2, col 7",
    );
    assert_at("{\"data\":[{\"a\":1}],\"b\":\"x\ty\"}", "at line 1, col 25");
}

#[test]
fn a_carriage_return_or_line_feed_in_a_wrapper_member_string_is_reported_at_its_own_column() {
    assert_at("{\"data\":[{\"a\":1}],\"b\":\"x\ry\"}", "at line 1, col 25");
    assert_at("{\"data\":[{\"a\":1}],\"b\":\"x\ny\"}", "at line 1, col 25");
}

#[test]
fn a_tab_in_a_nested_wrapper_member_is_reported_at_its_own_column() {
    assert_at(
        "{\"data\":[{\"a\":1}],\"b\":[\"x\",\"y\tz\"]}",
        "at line 1, col 30",
    );
    assert_at(
        "{\"data\":[{\"a\":1}],\"b\":{\"c\":\"x\ty\"}}",
        "at line 1, col 30",
    );
}
