use crate::common::options::options_for;
use crate::common::xlsx_book::write_xlsx;
use iqleb_core::{convert, verify_output, CsvOptions, OutputFormat};

const HEADER: &str = r#"<row r="1"><c r="A1" t="e"><v>#N/A</v></c><c r="B1" t="inlineStr"><is><t>b</t></is></c><c r="C1" t="e"><v>#DIV/0!</v></c></row>"#;

fn csv_of(rows: &str) -> String {
    let dir = tempfile::tempdir().unwrap();
    let book = write_xlsx(dir.path(), "book.xlsx", rows, &[]);
    let output = dir.path().join("book.csv");
    let report = convert(&book, &output, &options_for(OutputFormat::Csv), |_| {}).unwrap();
    verify_output(
        &book,
        &output,
        OutputFormat::Csv,
        report.rows,
        None,
        &CsvOptions::default(),
        &Default::default(),
    )
    .unwrap();
    let info = iqleb_core::inspect(&book, None).unwrap();
    let text = std::fs::read_to_string(&output).unwrap();
    assert_eq!(
        info.columns.len(),
        text.lines().next().unwrap().split(',').count()
    );
    text
}

#[test]
fn a_header_only_sheet_keeps_its_error_header_cells() {
    assert_eq!(csv_of(HEADER), "column_1,b,column_3\n");
}

#[test]
fn a_header_with_data_rows_keeps_its_error_header_cells() {
    let rows = format!(
        r#"{HEADER}<row r="2"><c r="A2"><v>1</v></c><c r="B2"><v>2</v></c><c r="C2"><v>3</v></c></row>"#
    );
    assert_eq!(csv_of(&rows), "column_1,b,column_3\n1,2,3\n");
}

#[test]
fn trailing_error_header_cells_beyond_the_data_are_kept() {
    let rows = format!(r#"{HEADER}<row r="2"><c r="B2"><v>2</v></c></row>"#);
    assert_eq!(csv_of(&rows), "column_1,b,column_3\n,2,\n");
}

#[test]
fn an_error_value_in_a_data_row_is_still_null_and_adds_no_column() {
    let rows = r#"<row r="1"><c r="A1" t="inlineStr"><is><t>a</t></is></c></row><row r="2"><c r="A2"><v>1</v></c><c r="B2" t="e"><v>#N/A</v></c></row>"#;
    assert_eq!(csv_of(rows), "a\n1\n");
}

#[test]
fn a_header_row_of_only_error_cells_is_still_skipped_as_an_empty_row() {
    let rows = r#"<row r="1"><c r="A1" t="e"><v>#N/A</v></c></row><row r="2"><c r="A2" t="inlineStr"><is><t>h</t></is></c></row><row r="3"><c r="A3"><v>1</v></c></row>"#;
    assert_eq!(csv_of(rows), "h\n1\n");
}

#[test]
fn a_header_ending_in_a_blank_cell_keeps_today_extent() {
    let dir = tempfile::tempdir().unwrap();
    let rows = r#"<row r="1"><c r="A1" t="inlineStr"><is><t>x</t></is></c><c r="B1"/></row>"#;
    let book = write_xlsx(dir.path(), "x.xlsx", rows, &[]);
    assert_eq!(iqleb_core::inspect(&book, None).unwrap().columns.len(), 1);
}
