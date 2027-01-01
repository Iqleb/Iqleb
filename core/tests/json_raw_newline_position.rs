use crate::common::error_fields::refuse;
use iqleb_core::OutputFormat;

fn message(name: &str, body: &[u8]) -> String {
    let dir = tempfile::tempdir().unwrap();
    refuse(dir.path(), name, body, OutputFormat::Csv).to_string()
}

fn assert_at(name: &str, body: &[u8], position: &str) {
    let message = message(name, body);
    assert!(message.ends_with(position), "{message}");
}

#[test]
fn a_raw_line_feed_is_reported_at_its_own_line_and_column() {
    assert_at("a.json", b"[{\"a\":\"x\ny\"}]", "at line 1, col 9");
    assert_at(
        "b.json",
        b"[\n  {\"id\": 1, \"note\": \"line one\nline two\"}\n]\n",
        "at line 2, col 30",
    );
}

#[test]
fn a_backslash_before_a_line_feed_is_reported_at_the_backslash() {
    assert_at("a.json", b"[{\"a\":\"x\\\ny\"}]", "at line 1, col 9");
}

#[test]
fn a_raw_line_feed_in_a_key_or_a_wrapper_is_reported_at_its_own_position() {
    assert_at("a.json", b"[{\"a\nb\":1}]", "at line 1, col 5");
    let wrapper = message("a.json", b"{\"data\":[{\"a\":1}],\n\"b\":\"x\ny\"}");
    assert!(wrapper.contains("at line 2, col "), "{wrapper}");
}

#[test]
fn a_raw_line_feed_deep_in_a_multi_line_record_is_reported_at_its_own_line_and_column() {
    assert_at(
        "a.json",
        b"[{\"a\":1,\n\"bb\":\"x\ny\"}]",
        "at line 2, col 8",
    );
    assert_at(
        "a.json",
        b"[\n{\"a\":1,\n\"bb\":2,\n\"ccc\":\"xy\nz\"}]",
        "at line 4, col 10",
    );
    assert_at(
        "a.json",
        b"[{\"a\":1,\n\"b\":2,\n\"c\":\"x\\\ny\"}]",
        "at line 3, col 7",
    );
}

#[test]
fn other_control_characters_keep_their_positions() {
    assert_at("a.json", b"[{\"a\":\"x\ty\"}]", "at line 1, col 9");
    assert_at("a.json", b"[{\"a\":\"x\ry\"}]", "at line 1, col 9");
    assert_at("a.json", b"[{\"a\":\"x\x00y\"}]", "at line 1, col 9");
    assert_at("a.json", b"[\n{\"a\":\"x\ty\"}]", "at line 2, col 8");
    assert_at(
        "a.json",
        b"[\r\n{\"a\":\"x\r\ny\"}\r\n]",
        "at line 2, col 8",
    );
}

#[test]
fn a_raw_line_feed_in_a_jsonl_record_is_reported_on_the_cut_line() {
    assert_at(
        "a.jsonl",
        b"{\"a\":1}\n{\"a\":\"x\ny\"}\n",
        "at line 2, col 7",
    );
}
