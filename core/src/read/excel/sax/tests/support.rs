use super::*;

pub(super) fn walk(xml: &str, styles: &[Classification], shared: &SharedStrings) -> Vec<Vec<Data>> {
    let wrapped = format!("<worksheet><sheetData>{xml}</sheetData></worksheet>");
    let mut rows: Vec<Vec<Data>> = Vec::new();
    walk_sheet(
        wrapped.as_bytes(),
        "xl/worksheets/sheet1.xml",
        styles,
        shared,
        false,
        RowBound::UNBOUNDED,
        |cells| {
            rows.push(cells.to_vec());
            Ok(())
        },
    )
    .unwrap();
    rows
}

pub(super) const CELL_OPEN: &str = r#"<c r="A1" t="str"><v>"#;

pub(super) const CELL_CLOSE: &str = "</v></c>";

pub(super) fn one_cell_sheet(value: &str) -> String {
    format!(
        r#"<worksheet><sheetData><row r="1">{CELL_OPEN}{value}{CELL_CLOSE}</row></sheetData></worksheet>"#
    )
}

pub(super) fn walk_bounded(xml: &str, budget: u64) -> Result<Vec<Vec<Data>>, IqlebError> {
    let mut rows: Vec<Vec<Data>> = Vec::new();
    walk_sheet_bounded(
        xml.as_bytes(),
        "xl/worksheets/sheet1.xml",
        budget,
        &no_styles(),
        &SharedStrings::empty(),
        false,
        RowBound::UNBOUNDED,
        |cells| {
            rows.push(cells.to_vec());
            Ok(())
        },
    )?;
    Ok(rows)
}

pub(super) fn walk_raw(xml: &str) -> Result<Vec<Vec<Data>>, IqlebError> {
    walk_bounded(xml, MAX_CELL_XML_BYTES)
}

pub(super) fn rows_of(xml: &str) -> Vec<Vec<Data>> {
    walk(xml, &no_styles(), &SharedStrings::empty())
}

pub(super) fn assert_read_failed(result: Result<Vec<Vec<Data>>, IqlebError>) {
    assert!(
        matches!(result, Err(IqlebError::ReadFailed { .. })),
        "expected ReadFailed for truncated sheet XML, got {result:?}"
    );
}

pub(super) fn no_styles() -> Vec<Classification> {
    Vec::new()
}

pub(super) fn is_empty(d: &Data) -> bool {
    matches!(d, Data::Empty)
}
