use super::excel_support::{hand_built_sheet, write_workbook_with_extras};
use crate::common::options::options_for;
use iqleb_core::{convert, inspect, OutputFormat};
use std::path::{Path, PathBuf};

const DATE_STYLES: &str = r#"<styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><cellXfs count="2"><xf numFmtId="0"/><xf numFmtId="14" applyNumberFormat="1"/></cellXfs></styleSheet>"#;

fn header(cell: &str, text: &str) -> String {
    format!(r#"<row r="1"><c r="{cell}" t="inlineStr"><is><t>{text}</t></is></c></row>"#)
}

fn workbook(dir: &Path, name: &str, rows: &str) -> PathBuf {
    write_workbook_with_extras(
        dir,
        name,
        &hand_built_sheet("", rows),
        Some(DATE_STYLES),
        None,
        None,
    )
}

fn notes_of(input: &Path) -> (Vec<String>, Vec<String>) {
    let output = input.with_extension("csv");
    let report = convert(input, &output, &options_for(OutputFormat::Csv), |_| {}).unwrap();
    (report.notes, inspect(input, None).unwrap().notes)
}

#[test]
fn a_date_column_of_real_dates_raises_no_note() {
    let dir = tempfile::tempdir().unwrap();
    let rows = format!(
        r#"{}<row r="2"><c r="A2" s="1"><v>45000</v></c></row><row r="3"><c r="A3" s="1"><v>45001.5</v></c></row>"#,
        header("A1", "d")
    );
    let input = workbook(dir.path(), "dates_ok", &rows);

    let (converted, inspected) = notes_of(&input);

    assert!(converted.is_empty(), "{converted:?}");
    assert!(inspected.is_empty(), "{inspected:?}");
    assert_eq!(
        std::fs::read_to_string(input.with_extension("csv")).unwrap(),
        "d\n2023-03-15T00:00:00\n2023-03-16T12:00:00\n"
    );
}

#[test]
fn the_truncation_note_names_the_column_when_column_a_is_empty() {
    let dir = tempfile::tempdir().unwrap();
    let rows = format!(
        r#"{}<row r="2"><c r="B2" t="d"><v>2024-01-15T10:30:00.123456789</v></c></row>"#,
        header("B1", "ts")
    );
    let input = workbook(dir.path(), "trunc_b", &rows);
    let expected = ["Lost detail in columns: ts ns -> us (truncated; 1 cell)"];

    let (converted, inspected) = notes_of(&input);

    assert_eq!(converted, expected);
    assert_eq!(inspected, expected);
}

#[test]
fn the_out_of_range_note_names_the_column_when_column_a_is_empty() {
    let dir = tempfile::tempdir().unwrap();
    let rows = format!(
        r#"{}<row r="2"><c r="B2" s="1"><v>3000000</v></c></row>"#,
        header("B1", "d")
    );
    let input = workbook(dir.path(), "oor_b", &rows);
    let expected =
        "Changed column types: d -> text (1 date cell outside the Excel date range kept as serial numbers)";

    let (converted, inspected) = notes_of(&input);

    assert_eq!(converted, [expected]);
    assert_eq!(inspected, [expected]);
}
