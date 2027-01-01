use super::support::*;
use crate::common::write_file;
use iqleb_core::{convert, OutputFormat};

#[test]
fn awkward_text_survives_the_round_trip() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "t.jsonl",
        "{\"s\":\"  lead and  double  and trail  \"}\n{\"s\":\"a\\tb\\nc & <d> \\\"q\\\"\"}\n",
    );
    let (ods, _) = to_ods(&input);
    assert!(part(&ods, "content.xml").contains(
        "<text:p><text:s text:c=\"2\"/>lead and <text:s/>double <text:s/>and trail<text:s text:c=\"2\"/></text:p>"
    ));
    let rows = back_as_rows(&ods);
    assert_eq!(rows[0]["s"], "  lead and  double  and trail  ");
    assert_eq!(rows[1]["s"], "a\tb\nc & <d> \"q\"");
}

#[test]
fn a_character_xml_cannot_hold_is_refused_and_the_destination_kept() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "t.jsonl", "{\"s\":\"a\\u000bb\"}\n");
    let output = dir.path().join("t.ods");
    std::fs::write(&output, KEPT).unwrap();

    let error = convert(&input, &output, &options(OutputFormat::Ods), |_| {}).unwrap_err();

    assert!(error.to_string().contains("U+000B"), "{error}");
    assert_eq!(std::fs::read_to_string(&output).unwrap(), KEPT);
    assert_eq!(temp_files_in(dir.path()), Vec::<String>::new());
}

#[test]
fn line_feeds_in_data_cells_are_line_breaks_and_carriage_returns_are_kept() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "t.jsonl", "{\"s\":\"a\\r\\nb\\rc\\nd\"}\n");

    let (output, _) = to_ods(&input);

    assert!(
        part(&output, "content.xml").contains("a&#13;<text:line-break/>b&#13;c<text:line-break/>d")
    );
}

#[test]
fn single_edge_spaces_and_carriage_returns_are_kept() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "t.jsonl",
        "{\"s\":\" a \"}\n{\"s\":\"x\\r\\ny\\rz\"}\n{\"s\":\"p q\"}\n",
    );

    let (ods, _) = to_ods(&input);

    let rows = back_as_rows(&ods);
    assert_eq!(rows[0]["s"], " a ");
    assert_eq!(rows[1]["s"], "x\r\ny\rz");
    assert_eq!(rows[2]["s"], "p q");
    let content = part(&ods, "content.xml");
    assert!(content.contains("<text:p>p q</text:p>"));
    assert!(content.contains("<text:p><text:s/>a<text:s/></text:p>"));
}

#[test]
fn a_noncharacter_is_refused_naming_its_code_point() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "t.jsonl", "{\"s\":\"a\\uffffb\"}\n");
    let output = dir.path().join("t.ods");

    let error = convert(&input, &output, &options(OutputFormat::Ods), |_| {}).unwrap_err();

    assert!(error.to_string().contains("U+FFFF"), "{error}");
}
