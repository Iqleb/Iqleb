use crate::common::packages::zip_part;
use crate::common::{convert_to, write_file};
use iqleb_core::OutputFormat;
use serde_json::Value;
use std::path::Path;

fn read_back(dir: &Path, line: &str) -> (Value, String) {
    let input = write_file(dir, "t.ndjson", format!("{line}\n"));
    let ods = convert_to(&input, OutputFormat::Ods);
    let content = zip_part(&ods, "content.xml");
    let back = std::fs::read_to_string(convert_to(&ods, OutputFormat::Jsonl)).unwrap();
    (serde_json::from_str(back.trim()).unwrap(), content)
}

fn round_trip(dir: &Path, cell: &str) -> (String, String) {
    let (row, content) = read_back(dir, &serde_json::json!({ "a": cell }).to_string());
    (row["a"].as_str().unwrap().to_string(), content)
}

#[test]
fn carriage_returns_and_line_feeds_in_every_order_read_back_as_written() {
    for cell in [
        "x\ry",
        "l1\r\nl2",
        "l1\n\rl2",
        "\rx",
        "x\r",
        "\r",
        "\r\n",
        "\n\r",
        "\r\r",
        "a\r\n\r\nb",
        "\r\n\r\n",
        "a \r b",
        "a\r\tb",
    ] {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(round_trip(dir.path(), cell).0, cell, "{cell:?}");
    }
}

#[test]
fn a_carriage_return_is_a_character_reference_and_a_line_feed_stays_a_line_break() {
    let dir = tempfile::tempdir().unwrap();
    let (_, content) = round_trip(dir.path(), "l1\r\nl2\rl3\nl4");
    assert!(content.contains("l1&#13;<text:line-break/>l2&#13;l3<text:line-break/>l4"));
}

#[test]
fn column_names_differing_only_by_line_break_style_are_written_and_read_back_as_written() {
    let dir = tempfile::tempdir().unwrap();
    let (row, _) = read_back(
        dir.path(),
        "{\"x\\ny\":1,\"x\\ry\":2,\"x\\r\\ny\":3,\"x\\n\\ry\":4}",
    );
    assert_eq!(row["x\ny"], 1);
    assert_eq!(row["x\ry"], 2);
    assert_eq!(row["x\r\ny"], 3);
    assert_eq!(row["x\n\ry"], 4);
}

#[test]
fn a_space_after_a_carriage_return_is_a_plain_character_like_one_after_any_other_character() {
    let dir = tempfile::tempdir().unwrap();
    let (_, content) = round_trip(dir.path(), "a\r b");
    assert!(content.contains("<text:p>a&#13; b</text:p>"));
}
