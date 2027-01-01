use crate::common::options::options_for;
use crate::common::xlsx_book::write_xlsx;
use iqleb_core::{convert, IqlebError, OutputFormat};
use std::path::Path;

const HEADER: &str = r#"<row r="1"><c r="A1" t="inlineStr"><is><t>a</t></is></c><c r="B1" t="inlineStr"><is><t>b</t></is></c></row>"#;

fn jsonl_of(dir: &Path, cell: &str, shared: &[&str]) -> Result<String, IqlebError> {
    let rows = format!(r#"{HEADER}<row r="2"><c r="A2"><v>1</v></c>{cell}</row>"#);
    let book = write_xlsx(dir, "book.xlsx", &rows, shared);
    let output = dir.join("book.jsonl");
    convert(&book, &output, &options_for(OutputFormat::Jsonl), |_| {})?;
    Ok(std::fs::read_to_string(output).unwrap())
}

fn read(cell: &str) -> Result<String, IqlebError> {
    let dir = tempfile::tempdir().unwrap();
    jsonl_of(dir.path(), cell, &["x"])
}

#[test]
fn a_shared_string_cell_with_an_empty_value_element_is_an_empty_cell() {
    let out = read(r#"<c r="B2" t="s"><v/></c>"#).unwrap();
    assert_eq!(out, "{\"a\":1,\"b\":null}\n");
}

#[test]
fn a_shared_string_cell_without_a_value_element_is_an_empty_cell() {
    let out = read(r#"<c r="B2" t="s"></c>"#).unwrap();
    assert_eq!(out, "{\"a\":1,\"b\":null}\n");
}

#[test]
fn a_shared_string_cell_with_a_blank_value_is_an_empty_cell() {
    let out = read(r#"<c r="B2" t="s"><v> </v></c>"#).unwrap();
    assert_eq!(out, "{\"a\":1,\"b\":null}\n");
}

#[test]
fn a_valid_shared_string_index_still_resolves() {
    let out = read(r#"<c r="B2" t="s"><v>0</v></c>"#).unwrap();
    assert_eq!(out, "{\"a\":1,\"b\":\"x\"}\n");
}

#[test]
fn a_non_numeric_shared_string_index_is_refused_naming_sheet_and_cell() {
    let message = read(r#"<c r="B2" t="s"><v>abc</v></c>"#)
        .unwrap_err()
        .to_string();
    assert!(
        message.contains(r#"shared string index "abc""#),
        "{message}"
    );
    assert!(message.contains("'Data'"), "{message}");
    assert!(message.contains("B2"), "{message}");
}

#[test]
fn a_shared_string_index_past_the_table_is_refused_naming_sheet_and_cell() {
    let message = read(r#"<c r="B2" t="s"><v>7</v></c>"#)
        .unwrap_err()
        .to_string();
    assert!(
        message.contains("shared string index 7 is out of range"),
        "{message}"
    );
    assert!(message.contains("'Data'"), "{message}");
    assert!(message.contains("B2"), "{message}");
}

#[test]
fn the_cell_reference_in_the_message_spells_every_column_letter() {
    for reference in ["B2", "Z2", "AA2", "AZ2", "BA2", "ZZ2", "AAA2"] {
        let message = read(&format!(r#"<c r="{reference}" t="s"><v>abc</v></c>"#))
            .unwrap_err()
            .to_string();
        assert!(
            message.ends_with(&format!("(sheet 'Data', cell {reference})")),
            "{message}"
        );
    }
}

#[test]
fn other_cell_errors_do_not_name_the_cell() {
    for cell in [
        r#"<c r="B2" t="b"><v>2</v></c>"#,
        r#"<c r="B2"><v>abc</v></c>"#,
    ] {
        let message = read(cell).unwrap_err().to_string();
        assert!(!message.contains("cell B2"), "{message}");
        assert!(!message.contains("sheet 'Data'"), "{message}");
    }
}

#[test]
fn a_cell_without_a_coordinate_is_named_by_its_position() {
    let message = read(r#"<c t="s"><v>abc</v></c>"#).unwrap_err().to_string();
    assert!(message.contains("B2"), "{message}");
}

#[test]
fn an_empty_value_element_in_every_other_cell_type_is_checked() {
    let null = "{\"a\":1,\"b\":null}\n";
    for cell in [
        r#"<c r="B2" t="n"><v/></c>"#,
        r#"<c r="B2"><v/></c>"#,
        r#"<c r="B2" t="e"><v/></c>"#,
        r#"<c r="B2" t="d"><v/></c>"#,
        r#"<c r="B2" t="str"><v/></c>"#,
        r#"<c r="B2" t="inlineStr"><is/></c>"#,
        r#"<c r="B2" t="inlineStr"></c>"#,
    ] {
        let out = read(cell).unwrap_or_else(|error| panic!("{cell}: {error}"));
        assert_eq!(out, null, "{cell}");
    }
}
