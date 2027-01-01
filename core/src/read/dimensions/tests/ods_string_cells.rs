use super::ods_text::{charged, repeated_row, table};
use crate::read::dimensions::limits::{ODS_CELL_BYTES, ODS_FORMULA_BYTES, ODS_STRING_CELL_BYTES};

const MIB: u64 = 1024 * 1024;

fn sheet(cell: &str, columns: u64, rows: u64) -> String {
    let cell = cell.replace("COLUMNS", &columns.to_string());
    table("S", &repeated_row(rows, &cell))
}

fn refused(xml: &str, budget: u64) -> bool {
    match charged(xml, budget) {
        Ok(()) => false,
        Err(error) => {
            assert_eq!(error.kind(), "needs-memory");
            true
        }
    }
}

const TEXT: &str = r#"<table:table-cell office:value-type="string" table:number-columns-repeated="COLUMNS"><text:p>x</text:p></table:table-cell>"#;
const ATTRIBUTE: &str = r#"<table:table-cell office:value-type="string" office:string-value="x" table:number-columns-repeated="COLUMNS"/>"#;
const DATE: &str = r#"<table:table-cell office:value-type="date" office:date-value="2020-01-01" table:number-columns-repeated="COLUMNS"/>"#;
const TIME: &str = r#"<table:table-cell office:value-type="time" office:time-value="PT01H00M00S" table:number-columns-repeated="COLUMNS"/>"#;
const FORMULA: &str = r#"<table:table-cell office:value-type="float" office:value="1" table:formula="of:=A1+A2" table:number-columns-repeated="COLUMNS"/>"#;
const NUMBER: &str = r#"<table:table-cell office:value-type="float" office:value="1" table:number-columns-repeated="COLUMNS"/>"#;
const EMPTY_STRING: &str =
    r#"<table:table-cell office:value-type="string" table:number-columns-repeated="COLUMNS"/>"#;
const BLANK: &str = r#"<table:table-cell table:number-columns-repeated="COLUMNS"/>"#;

#[test]
fn a_repeated_short_text_cell_is_refused_when_its_real_cost_exceeds_the_budget() {
    let xml = sheet(TEXT, 100, 10_000);
    assert!(refused(&xml, 100 * MIB));
    assert!(!refused(&xml, 160 * MIB));
}

#[test]
fn a_string_attribute_a_date_a_time_and_a_formula_are_each_charged_as_a_string_cell() {
    for cell in [ATTRIBUTE, DATE, TIME, FORMULA] {
        let xml = sheet(cell, 100, 10_000);
        assert!(refused(&xml, 100 * MIB), "{cell}");
        assert!(!refused(&xml, 400 * MIB), "{cell}");
    }
}

#[test]
fn numeric_blank_and_empty_string_cells_keep_the_per_cell_charge() {
    for cell in [NUMBER, BLANK, EMPTY_STRING] {
        let xml = sheet(cell, 100, 10_000);
        let cells = 100 * 10_000_u64;
        let budget = (cells * ODS_CELL_BYTES).div_ceil(32) * 32;
        if cell == BLANK {
            charged(&xml, 32).unwrap();
            continue;
        }
        charged(&xml, budget).unwrap();
        assert!(refused(&xml, budget - 32), "{cell}");
    }
}

#[test]
fn a_cell_with_text_and_a_formula_holds_two_strings() {
    let cell = r#"<table:table-cell office:value-type="string" table:formula="of:=A1" table:number-columns-repeated="COLUMNS"><text:p>x</text:p></table:table-cell>"#;
    charge_boundary(cell, ODS_STRING_CELL_BYTES, 2, 7, 7);
}

#[test]
fn rows_and_columns_both_multiply_the_string_count() {
    let wide = sheet(TEXT, 1_000, 10);
    let tall = sheet(TEXT, 10, 1_000);
    for xml in [&wide, &tall] {
        let size = 10_000 * (ODS_CELL_BYTES + ODS_STRING_CELL_BYTES) + (10_000 + 1) * 3;
        charged(xml, size.div_ceil(32) * 32).unwrap();
        assert!(refused(xml, size.div_ceil(32) * 32 - 32));
    }
}

#[test]
fn the_cell_charges_cover_the_stored_cell_and_its_allocation() {
    let data = std::mem::size_of::<calamine::Data>();
    let stored = data + std::mem::size_of::<String>();
    assert_eq!(data, 32);
    assert_eq!(stored, 56);
    let minimum_allocation = 32;
    assert!(ODS_CELL_BYTES >= 3 * data as u64);
    assert!(
        ODS_CELL_BYTES + ODS_STRING_CELL_BYTES
            >= (stored + minimum_allocation) as u64 + 2 * data as u64
    );
}

#[test]
fn a_value_attribute_with_a_paragraph_holds_one_string() {
    let cell = r#"<table:table-cell office:value-type="string" office:string-value="x" table:number-columns-repeated="COLUMNS"><text:p>x</text:p></table:table-cell>"#;
    charge_boundary(cell, ODS_STRING_CELL_BYTES, 1, 2, 2);
}

#[test]
fn a_value_attribute_alone_holds_one_string() {
    charge_boundary(ATTRIBUTE, ODS_STRING_CELL_BYTES, 1, 1, 1);
}

#[test]
fn a_formula_alone_holds_one_string() {
    charge_boundary(FORMULA, ODS_STRING_CELL_BYTES, 1, 9, 9);
}

#[test]
fn an_open_and_closed_blank_cell_holds_no_string() {
    let cell = r#"<table:table-cell table:number-columns-repeated="COLUMNS"></table:table-cell><table:table-cell office:value-type="float" office:value="1"/>"#;
    let xml = sheet(cell, 1_000, 1);
    let budget = (1_001_u64 * ODS_CELL_BYTES).div_ceil(32) * 32;
    charged(&xml, budget).unwrap();
    assert!(refused(&xml, budget - 32));
}

#[test]
fn an_open_and_closed_formula_cell_holds_one_string() {
    let cell = r#"<table:table-cell table:formula="of:=A1+A2" table:number-columns-repeated="COLUMNS"></table:table-cell>"#;
    charge_boundary(cell, ODS_STRING_CELL_BYTES, 1, 9, 9);
}

#[test]
fn an_open_and_closed_string_cell_with_a_formula_and_no_text_holds_one_string() {
    let cell = r#"<table:table-cell office:value-type="string" table:formula="of:=A1+A2" table:number-columns-repeated="COLUMNS"></table:table-cell>"#;
    charge_boundary(cell, ODS_STRING_CELL_BYTES, 1, 9, 9);
}

fn charge_boundary(cell: &str, per_cell: u64, strings: u64, text: u64, largest: u64) {
    let cells = 1_000;
    let xml = sheet(cell, cells, 1);
    let size = cells * (ODS_CELL_BYTES + per_cell * strings)
        + 3 * (cells * text + (largest * 2).div_ceil(3));
    let budget = size.div_ceil(32) * 32;
    charged(&xml, budget).unwrap();
    assert!(refused(&xml, budget - 32), "{cell}");
}

#[test]
fn inline_tabs_line_breaks_and_space_runs_are_charged_as_the_characters_the_reader_expands() {
    let elements = [
        ("<text:tab/>", 1),
        ("<text:tab></text:tab>", 1),
        ("<text:line-break/>", 1),
        ("<text:line-break></text:line-break>", 1),
        (r#"<text:s text:c="7"/>"#, 7),
        (r#"<text:s text:c="7"></text:s>"#, 7),
    ];
    for (element, bytes) in elements {
        let cell = format!(
            r#"<table:table-cell office:value-type="string" table:number-columns-repeated="COLUMNS"><text:p>{}</text:p></table:table-cell>"#,
            element.repeat(10)
        );
        let text = 10 * bytes;
        charge_boundary(&cell, ODS_STRING_CELL_BYTES, 1, text, text);
    }
}

#[test]
fn inline_elements_inside_an_annotation_are_not_charged() {
    let cell = r#"<table:table-cell office:value-type="string" table:number-columns-repeated="COLUMNS"><office:annotation><text:p><text:tab/><text:line-break/></text:p></office:annotation><text:p>x</text:p></table:table-cell>"#;
    charge_boundary(cell, ODS_STRING_CELL_BYTES, 1, 1, 1);
}

#[test]
fn a_display_paragraph_in_a_non_string_cell_is_not_charged_as_a_string() {
    let cells = [
        r#"<table:table-cell office:value-type="float" office:value="1" table:number-columns-repeated="COLUMNS"><text:p>1</text:p></table:table-cell>"#,
        r#"<table:table-cell office:value-type="boolean" office:boolean-value="true" table:number-columns-repeated="COLUMNS"><text:p>TRUE</text:p></table:table-cell>"#,
        r#"<table:table-cell office:value-type="percentage" office:value="0.5" table:number-columns-repeated="COLUMNS"><text:p>50%</text:p></table:table-cell>"#,
        r#"<table:table-cell office:value-type="currency" office:currency="USD" office:value="9" table:number-columns-repeated="COLUMNS"><text:p>$9.00</text:p></table:table-cell>"#,
    ];
    for cell in cells {
        let text = cell
            .split("<text:p>")
            .nth(1)
            .unwrap()
            .split('<')
            .next()
            .unwrap()
            .len() as u64;
        charge_boundary(cell, 0, 0, text, text);
    }
}

#[test]
fn only_a_number_cell_that_shows_padded_digits_is_charged_as_three_strings() {
    for (shown, bytes, strings) in [
        ("007", 3, 3),
        ("-07", 3, 3),
        ("<![CDATA[007]]>", 3, 3),
        ("&#48;07", 6, 3),
        ("0&#48;7", 6, 3),
        ("0", 1, 0),
        ("0.5", 3, 0),
        ("700", 3, 0),
    ] {
        let cell = format!(
            r#"<table:table-cell office:value-type="float" office:value="7" table:number-columns-repeated="COLUMNS"><text:p>{shown}</text:p></table:table-cell>"#
        );
        charge_boundary(&cell, ODS_STRING_CELL_BYTES, strings, bytes, bytes);
    }
}

#[test]
fn a_string_cell_with_a_paragraph_and_no_value_attribute_is_charged_as_one_string() {
    charge_boundary(TEXT, ODS_STRING_CELL_BYTES, 1, 1, 1);
}

#[test]
fn a_multibyte_string_attribute_and_formula_are_charged_by_their_bytes() {
    let name = "é".repeat(50);
    let attribute = format!(
        r#"<table:table-cell office:value-type="string" office:string-value="{name}" table:number-columns-repeated="COLUMNS"/>"#
    );
    charge_boundary(&attribute, ODS_STRING_CELL_BYTES, 1, 100, 100);
    let formula = format!(
        r#"<table:table-cell office:value-type="float" office:value="1" table:formula="of:={name}" table:number-columns-repeated="COLUMNS"/>"#
    );
    charge_boundary(&formula, ODS_FORMULA_BYTES, 1, 104, 104);
}

#[test]
fn an_open_and_closed_empty_string_cell_holds_no_string() {
    let cell = r#"<table:table-cell office:value-type="string" table:number-columns-repeated="COLUMNS"></table:table-cell>"#;
    charge_boundary(cell, 0, 0, 0, 0);
}
