use std::path::Path;

use super::super::ConversionLoad;
use super::*;
use crate::read::guard::XLSX_PRICES;

fn walk_charged(rows: &str, limit: u64, text_bytes: usize) -> Result<(), IqlebError> {
    let load = ConversionLoad::new(Path::new("book.xlsx"), XLSX_PRICES, limit);
    let bound = RowBound {
        text_bytes,
        load: Some(&load),
        ..RowBound::UNBOUNDED
    };
    let xml = format!("<worksheet><sheetData>{rows}</sheetData></worksheet>");
    walk_sheet(
        xml.as_bytes(),
        "xl/worksheets/sheet1.xml",
        &no_styles(),
        &SharedStrings::empty(),
        false,
        bound,
        |_| Ok(()),
    )
    .map(|_| ())
}

fn assert_limit_and_limit_plus_one(rows: &str, exact: u64) {
    walk_charged(rows, exact, usize::MAX).unwrap();
    let refused = walk_charged(rows, exact - 1, usize::MAX).unwrap_err();
    assert!(
        matches!(refused, IqlebError::NeedsMemory { .. }),
        "{refused:?}"
    );
}

#[test]
fn numeric_cells_are_charged_one_cell_price_each() {
    let rows =
        r#"<row r="1"><c r="A1"><v>1</v></c><c r="B1"><v>2</v></c><c r="C1"><v>3</v></c></row>"#;
    assert_limit_and_limit_plus_one(rows, 3 * XLSX_PRICES.cell);
}

#[test]
fn empty_cells_are_not_charged() {
    let rows = r#"<row r="1"><c r="A1"/><c r="B1"><v>2</v></c></row>"#;
    assert_limit_and_limit_plus_one(rows, XLSX_PRICES.cell);
}

#[test]
fn a_formula_cell_is_charged_its_cell_and_its_formula() {
    let rows = r#"<row r="1"><c r="A1"><f>1+1</f><v>2</v></c></row>"#;
    assert_limit_and_limit_plus_one(rows, XLSX_PRICES.cell + XLSX_PRICES.formula);
}

#[test]
fn a_text_cell_is_charged_its_cell_its_string_and_its_resolved_bytes() {
    let rows = r#"<row r="1"><c r="A1" t="str"><v>abcd</v></c></row>"#;
    assert_limit_and_limit_plus_one(
        rows,
        XLSX_PRICES.cell + XLSX_PRICES.string + 4 * XLSX_PRICES.text_copies,
    );
}

#[test]
fn an_inline_text_cell_is_charged_by_the_text_it_holds() {
    let rows = r#"<row r="1"><c r="A1" t="inlineStr"><is><t>abcdef</t></is></c></row>"#;
    assert_limit_and_limit_plus_one(
        rows,
        XLSX_PRICES.cell + XLSX_PRICES.string + 6 * XLSX_PRICES.text_copies,
    );
}

#[test]
fn a_date_typed_cell_is_charged_by_the_text_it_holds() {
    let rows = r#"<row r="1"><c r="A1" t="d"><v>2024-01-01</v></c></row>"#;
    assert_limit_and_limit_plus_one(
        rows,
        XLSX_PRICES.cell + XLSX_PRICES.string + 10 * XLSX_PRICES.text_copies,
    );
}

#[test]
fn the_charge_accumulates_across_rows() {
    let rows = r#"<row r="1"><c r="A1"><v>1</v></c></row><row r="2"><c r="A2"><v>2</v></c></row>"#;
    assert_limit_and_limit_plus_one(rows, 2 * XLSX_PRICES.cell);
}

#[test]
fn date_typed_text_counts_toward_the_per_row_text_bound() {
    let rows = r#"<row r="1"><c r="A1" t="d"><v>2024-01-01</v></c></row>"#;
    walk_charged(rows, u64::MAX, 10).unwrap();
    let refused = walk_charged(rows, u64::MAX, 9).unwrap_err();
    assert!(
        matches!(refused, IqlebError::NeedsMemory { .. }),
        "{refused:?}"
    );
}

#[test]
fn text_cells_count_toward_the_per_row_text_bound_at_the_same_figure() {
    let rows = r#"<row r="1"><c r="A1" t="str"><v>2024-01-01</v></c></row>"#;
    walk_charged(rows, u64::MAX, 10).unwrap();
    assert!(walk_charged(rows, u64::MAX, 9).is_err());
}

#[test]
fn the_shared_strings_table_is_charged_by_entries_and_its_cache() {
    let exact = 5 * XLSX_PRICES.table_entry + XLSX_PRICES.table_cache;
    let load = ConversionLoad::new(Path::new("book.xlsx"), XLSX_PRICES, exact);
    load.charge_table(5).unwrap();
    let load = ConversionLoad::new(Path::new("book.xlsx"), XLSX_PRICES, exact - 1);
    assert!(matches!(
        load.charge_table(5),
        Err(IqlebError::NeedsMemory { .. })
    ));
}
