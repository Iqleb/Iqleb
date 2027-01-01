use super::*;

#[test]
fn one_cell_cannot_hold_more_xml_than_the_per_cell_budget() {
    let value = "a".repeat(16 * 1024 * 1024 + 1);
    let result = walk_raw(&format!(
        r#"<worksheet><sheetData><row r="1"><c r="A1" t="str"><v>{value}</v></c></row></sheetData></worksheet>"#
    ));
    assert!(
        result.is_err(),
        "a cell holding more XML than the budget must be refused"
    );
}

#[test]
fn one_cell_cannot_accumulate_more_text_than_the_budget_across_events() {
    let chunk = "a".repeat(1024 * 1024);
    let mut value = String::new();
    for _ in 0..17 {
        value.push_str(&chunk);
        value.push_str("&amp;");
    }
    let result = walk_raw(&format!(
        r#"<worksheet><sheetData><row r="1"><c r="A1" t="str"><v>{value}</v></c></row></sheetData></worksheet>"#
    ));
    assert!(
        result.is_err(),
        "text accumulated across many events in one cell must be refused"
    );
}

#[test]
fn one_inline_string_cannot_exceed_the_per_cell_budget() {
    let value = "a".repeat(16 * 1024 * 1024 + 1);
    let result = walk_raw(&format!(
        r#"<worksheet><sheetData><row r="1"><c r="A1" t="inlineStr"><is><t>{value}</t></is></c></row></sheetData></worksheet>"#
    ));
    assert!(
        result.is_err(),
        "an inline string larger than the budget must be refused"
    );
}

#[test]
fn a_cell_at_or_below_the_xml_budget_converts_and_above_it_is_refused() {
    let value = "a".repeat(4096);
    let sheet = one_cell_sheet(&value);
    let cell_bytes = (CELL_OPEN.len() + value.len() + CELL_CLOSE.len()) as u64;

    let below = walk_bounded(&sheet, cell_bytes + 1024).expect("below the budget converts");
    assert!(matches!(&below[0][0], Data::String(s) if s.len() == value.len()));

    let at = walk_bounded(&sheet, cell_bytes).expect("exactly at the budget converts");
    assert!(matches!(&at[0][0], Data::String(s) if s.len() == value.len()));

    assert!(
        walk_bounded(&sheet, cell_bytes - 1).is_err(),
        "one byte past the budget must be refused"
    );
}

#[test]
fn the_budget_applies_per_cell_not_per_sheet() {
    let value = "a".repeat(1024);
    let cell = format!(r#"<c t="str"><v>{value}{CELL_CLOSE}"#);
    let cell_bytes = cell.len() as u64;
    let rows: String = (1..=8)
        .map(|row| format!(r#"<row r="{row}">{cell}</row>"#))
        .collect();
    let sheet = format!("<worksheet><sheetData>{rows}</sheetData></worksheet>");

    let walked = walk_bounded(&sheet, cell_bytes).expect("each cell fits its own budget");
    assert_eq!(walked.len(), 8);
}

#[test]
fn the_last_grid_coordinate_retains_its_value() {
    let rows = rows_of(r#"<row r="1048576"><c r="XFD1048576"><v>7</v></c></row>"#);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].len(), MAX_EXCEL_COLUMNS as usize);
    assert_eq!(rows[0].last(), Some(&Data::Float(7.0)));
    assert!(rows[0][..rows[0].len() - 1]
        .iter()
        .all(|v| *v == Data::Empty));
}

#[test]
fn an_omitted_row_past_the_grid_is_refused_when_it_contains_cells() {
    let sheet = r#"<worksheet><sheetData><row r="1048576"><c><v>7</v></c></row><row><c><v>99</v></c></row></sheetData></worksheet>"#;
    let error = walk_bounded(sheet, MAX_CELL_XML_BYTES).unwrap_err();
    assert_eq!(error.kind(), "read-failed");
    assert!(error.to_string().contains("row coordinate"));
}

#[test]
fn a_refused_cell_names_the_budget_it_exceeded() {
    let sheet = one_cell_sheet(&"a".repeat(4096));
    let error = walk_bounded(&sheet, 64).expect_err("an oversized cell must be refused");
    let message = error.to_string();
    assert!(
        message.contains("64 bytes"),
        "the refusal must name the limit and its units: {message}"
    );
}
