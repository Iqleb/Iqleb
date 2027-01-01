use crate::common::ods_book::{jsonl, ods_with_body};
use std::path::{Path, PathBuf};

const SHEETJS_STYLE: &str = r#"      <table:table table:name="Sheet1">
        <table:table-row>
          <table:table-cell office:value-type="string"><text:p>a</text:p></table:table-cell>
          <table:table-cell office:value-type="string"><text:p>b</text:p></table:table-cell>
        </table:table-row>
        <table:table-row>
          <table:table-cell office:value-type="float" office:value="1"><text:p>1</text:p></table:table-cell>
          <table:table-cell office:value-type="string"><text:p>x</text:p></table:table-cell>
        </table:table-row>
      </table:table>"#;

const EXPECTED: &str = "{\"a\":1,\"b\":\"x\"}\n";

#[test]
fn whitespace_after_a_row_start_tag_is_ignored() {
    let dir = tempfile::tempdir().unwrap();
    let book = ods_with_body(dir.path(), SHEETJS_STYLE);
    assert_eq!(jsonl(&book).unwrap(), EXPECTED);
}

#[test]
fn whitespace_after_a_cell_end_tag_is_ignored() {
    let dir = tempfile::tempdir().unwrap();
    let body = SHEETJS_STYLE.replace("</table:table-cell>", "</table:table-cell>\n    ");
    let book = ods_with_body(dir.path(), &body);
    assert_eq!(jsonl(&book).unwrap(), EXPECTED);
}

#[test]
fn whitespace_inside_a_cell_around_its_paragraphs_is_ignored() {
    let dir = tempfile::tempdir().unwrap();
    let body = SHEETJS_STYLE
        .replace(
            "<table:table-cell office:value-type=\"string\">",
            "<table:table-cell office:value-type=\"string\">\n    ",
        )
        .replace(
            "</text:p></table:table-cell>",
            "</text:p>\n  </table:table-cell>",
        )
        .replace(
            "<table:table-cell office:value-type=\"float\" office:value=\"1\">",
            "<table:table-cell office:value-type=\"float\" office:value=\"1\">\n    ",
        );
    let book = ods_with_body(dir.path(), &body);
    assert_eq!(jsonl(&book).unwrap(), EXPECTED);
}

#[test]
fn whitespace_inside_a_paragraph_stays_significant() {
    let dir = tempfile::tempdir().unwrap();
    let body = r#"      <table:table table:name="Sheet1">
        <table:table-row>
          <table:table-cell office:value-type="string"><text:p>h</text:p></table:table-cell>
        </table:table-row>
        <table:table-row>
          <table:table-cell office:value-type="string"><text:p>a<text:s text:c="3"/>b <text:span>c</text:span> d</text:p></table:table-cell>
        </table:table-row>
      </table:table>"#;
    let book = ods_with_body(dir.path(), body);
    assert_eq!(jsonl(&book).unwrap(), "{\"h\":\"a   b c d\"}\n");
}

#[test]
fn text_between_cells_that_is_not_whitespace_is_still_refused() {
    let dir = tempfile::tempdir().unwrap();
    let body = SHEETJS_STYLE.replace(
        "</table:table-cell>\n        </table:table-row>",
        "</table:table-cell>stray\n        </table:table-row>",
    );
    let book = ods_with_body(dir.path(), &body);
    assert!(jsonl(&book).is_err());
}

#[test]
fn an_indented_cell_keeps_its_tab_and_line_break() {
    let dir = tempfile::tempdir().unwrap();
    let body = r#"      <table:table table:name="Sheet1">
        <table:table-row>
          <table:table-cell office:value-type="string"><text:p>a</text:p></table:table-cell>
          <table:table-cell office:value-type="string"><text:p>b</text:p></table:table-cell>
        </table:table-row>
        <table:table-row>
          <table:table-cell office:value-type="string">
            <text:p>x<text:tab/>y<text:line-break/>z</text:p>
          </table:table-cell>
          <table:table-cell office:value-type="string"><text:p>plain</text:p></table:table-cell>
        </table:table-row>
      </table:table>"#;
    let book = ods_with_body(dir.path(), body);
    assert_eq!(
        jsonl(&book).unwrap(),
        "{\"a\":\"x\\ty\\nz\",\"b\":\"plain\"}\n"
    );
}

#[test]
fn a_blank_span_inside_an_indented_paragraph_keeps_its_space_beside_a_tab() {
    let dir = tempfile::tempdir().unwrap();
    let body = r#"      <table:table table:name="Sheet1">
        <table:table-row>
          <table:table-cell office:value-type="string"><text:p>a</text:p></table:table-cell>
        </table:table-row>
        <table:table-row>
          <table:table-cell office:value-type="string">
            <text:p>x<text:span> </text:span>y<text:tab/>z</text:p>
          </table:table-cell>
        </table:table-row>
      </table:table>"#;
    let book = ods_with_body(dir.path(), body);
    assert_eq!(jsonl(&book).unwrap(), "{\"a\":\"x y\\tz\"}\n");
}

const FLAT_TABLE: &str = r#"<table:table table:name="Sheet1"><table:table-row><table:table-cell office:value-type="string"><text:p>a</text:p></table:table-cell><table:table-cell office:value-type="string"><text:p>b</text:p></table:table-cell></table:table-row><table:table-row><table:table-cell office:value-type="float" office:value="1"><text:p>1</text:p></table:table-cell><table:table-cell office:value-type="string"><text:p>x</text:p></table:table-cell></table:table-row></table:table>"#;

fn book_with_container(dir: &Path, container: &str, children: &str, separator: &str) -> PathBuf {
    let element = format!("<{container}>{separator}{children}{separator}</{container}>");
    ods_with_body(dir, &format!("{FLAT_TABLE}{element}"))
}

#[test]
fn whitespace_between_named_ranges_is_ignored() {
    let dir = tempfile::tempdir().unwrap();
    let children = r#"<table:named-range table:name="r" table:cell-range-address="Sheet1.A1" table:base-cell-address="Sheet1.A1"/>
      <table:named-range table:name="s" table:cell-range-address="Sheet1.A2" table:base-cell-address="Sheet1.A1"/>"#;
    let book = book_with_container(dir.path(), "table:named-expressions", children, "\n    ");
    assert_eq!(jsonl(&book).unwrap(), EXPECTED);
}

#[test]
fn text_between_named_ranges_that_is_not_whitespace_is_still_refused() {
    let dir = tempfile::tempdir().unwrap();
    let children = r#"<table:named-range table:name="r" table:cell-range-address="Sheet1.A1" table:base-cell-address="Sheet1.A1"/>stray"#;
    let book = book_with_container(dir.path(), "table:named-expressions", children, "\n    ");
    let error = jsonl(&book).unwrap_err();
    assert!(error.contains("table:named-expressions"), "{error}");
}

#[test]
fn an_entity_between_named_ranges_is_still_refused() {
    let dir = tempfile::tempdir().unwrap();
    let children = r#"<table:named-range table:name="r" table:cell-range-address="Sheet1.A1" table:base-cell-address="Sheet1.A1"/>&#32;"#;
    let book = book_with_container(dir.path(), "table:named-expressions", children, "\n    ");
    assert!(jsonl(&book).is_err());
}

#[test]
fn tabs_and_carriage_returns_between_named_ranges_are_ignored() {
    let dir = tempfile::tempdir().unwrap();
    let children = r#"<table:named-range table:name="r" table:cell-range-address="Sheet1.A1" table:base-cell-address="Sheet1.A1"/>"#;
    let book = book_with_container(dir.path(), "table:named-expressions", children, "\r\n\t");
    assert_eq!(jsonl(&book).unwrap(), EXPECTED);
}
