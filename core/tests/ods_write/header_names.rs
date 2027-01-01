use super::support::*;
use crate::common::write_file;
use iqleb_core::{convert, OutputFormat};

#[test]
fn header_names_differing_by_trailing_spaces_or_a_lone_line_break_are_written() {
    let dir = tempfile::tempdir().unwrap();
    let line =
        serde_json::json!({ "x": 1, "X": 6, "x ": 2, "x\ny": 3, "xy": 4, "x\n\ny": 5 }).to_string();
    let input = write_file(dir.path(), "t.jsonl", format!("{line}\n"));

    let (output, _) = to_ods(&input);

    let rows = back_as_rows(&output);
    assert_eq!(rows[0]["X"], 6);
    assert_eq!(rows[0]["x\ny"], 3);
    assert_eq!(rows[0]["x\n\ny"], 5);
}

#[test]
fn a_header_name_longer_than_a_cell_allows_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "t.jsonl",
        format!("{{\"{}\":1}}\n", "h".repeat(32_768)),
    );
    let output = dir.path().join("t.ods");

    let error = convert(&input, &output, &options(OutputFormat::Ods), |_| {}).unwrap_err();

    assert!(error.to_string().contains("32,767"), "{error}");
    assert!(!output.exists());
}

#[test]
fn an_empty_column_name_is_written_as_a_space_and_keeps_every_row() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "t.jsonl", "{\"\":\"v1\"}\n{\"\":\"v2\"}\n");

    let (ods, _) = to_ods(&input);

    assert!(part(&ods, "content.xml").contains("<text:p><text:s/></text:p>"));
    let rows = back_as_rows(&ods);
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[1]["column_1"], "v2");
}
