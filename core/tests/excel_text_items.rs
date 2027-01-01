use super::excel_support::{hand_built_sheet, jsonl_of, write_workbook_with_extras};
use iqleb_core::{convert, ConvertOptions};
use std::path::{Path, PathBuf};

fn workbook(dir: &Path, sheet: &str, table: &str) -> PathBuf {
    write_workbook_with_extras(dir, "items", sheet, None, Some(table), None)
}

fn refusal(sheet: &str, table: &str) -> String {
    let dir = tempfile::tempdir().unwrap();
    let book = workbook(dir.path(), sheet, table);
    let output = dir.path().join("out.csv");
    convert(&book, &output, &ConvertOptions::default(), |_| {})
        .unwrap_err()
        .to_string()
}

#[test]
fn line_breaks_between_the_elements_of_a_text_item_are_not_cell_text() {
    let item = "\n  <r>\n    <t>Net </t>\n  </r>\n  <r>\n    <t>price</t>\n  </r>\n";
    let sheet = hand_built_sheet(
        "",
        &format!(
            r#"<row r="1"><c r="A1" t="inlineStr"><is><t>a</t></is></c><c r="B1" t="inlineStr"><is><t>b</t></is></c></row><row r="2"><c r="A2" t="s"><v>0</v></c><c r="B2" t="inlineStr"><is>{item}</is></c></row>"#
        ),
    );
    let table = format!("<sst>\n<si>{item}</si>\n</sst>");
    let dir = tempfile::tempdir().unwrap();
    let book = workbook(dir.path(), &sheet, &table);
    assert_eq!(
        jsonl_of(&book, dir.path()),
        [r#"{"a":"Net price","b":"Net price"}"#]
    );
}

#[test]
fn a_text_item_cut_off_after_the_table_has_ended_is_refused() {
    let sheet = hand_built_sheet("", r#"<row r="1"><c r="A1" t="s"><v>0</v></c></row>"#);
    let message = refusal(&sheet, "<sst></sst><si><t>x");
    assert!(message.contains("truncated shared strings"), "{message}");
}

#[test]
fn a_sheet_cut_off_inside_an_inline_text_is_refused() {
    let sheet = r#"<worksheet><sheetData><row r="1"><c r="A1" t="inlineStr"><is><t>x"#;
    let message = refusal(sheet, "<sst/>");
    assert!(message.contains("truncated sheet"), "{message}");
}
