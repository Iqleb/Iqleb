use crate::common::options::options_for;
use crate::common::xlsx_book::write_xlsx;
use iqleb_core::{convert, inspect, OutputFormat};

const ERRORS: &str = r##"<row r="1"><c r="A1" t="e"><v>#DIV/0!</v></c><c r="B1" t="e"><v>#N/A</v></c></row><row r="2"><c r="A2" t="e"><v>#VALUE!</v></c></row>"##;

fn refusal_of(rows: &str) -> (String, Vec<(&'static str, String)>) {
    let dir = tempfile::tempdir().unwrap();
    let book = write_xlsx(dir.path(), "book.xlsx", rows, &[]);
    let inspected = inspect(&book, None).unwrap_err();
    let output = dir.path().join("book.csv");
    let converted = convert(&book, &output, &options_for(OutputFormat::Csv), |_| {}).unwrap_err();
    assert_eq!(inspected.to_string(), converted.to_string());
    assert_eq!(converted.kind(), "empty-input");
    assert!(!output.exists());
    let path = book.display().to_string();
    (
        converted.to_string().replace(&path, "BOOK"),
        converted.fields(),
    )
}

#[test]
fn a_sheet_of_only_error_cells_says_it_holds_only_error_values() {
    let (message, fields) = refusal_of(ERRORS);
    assert_eq!(
        message,
        "'BOOK' contains no data to convert — sheet 'Data' holds only error values."
    );
    assert!(fields.contains(&("detailTag", "sheet-is-empty".to_string())));
    assert!(fields.contains(&("sheet", "Data".to_string())));
}

#[test]
fn a_really_empty_sheet_keeps_is_empty() {
    for rows in ["", r#"<row r="1"><c r="A1"/></row>"#] {
        let (message, _) = refusal_of(rows);
        assert_eq!(
            message,
            "'BOOK' contains no data to convert — sheet 'Data' is empty."
        );
    }
}

#[test]
fn a_sheet_with_a_value_beside_error_cells_converts() {
    let dir = tempfile::tempdir().unwrap();
    let rows = format!(r#"{ERRORS}<row r="3"><c r="A3"><v>7</v></c></row>"#);
    let book = write_xlsx(dir.path(), "book.xlsx", &rows, &[]);
    assert_eq!(inspect(&book, None).unwrap().columns.len(), 1);
}
