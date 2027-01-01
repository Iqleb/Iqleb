use super::ods_scanning::write_ods;
use super::ods_text::repeated_row as row;
use super::support::{ods_sheets, ods_text_bytes};
use super::*;
use crate::read::dimensions::ods::{ods_sheets_and_texts, OdsScanError};

const DAMAGED_CELL: &str = r#"<table:table-cell table:number-columns-repeated="2" office:value-type="float" style=plain/>"#;

fn table(rows: &str) -> String {
    format!(r#"<table:table table:name="S">{rows}</table:table>"#)
}

fn message(error: OdsScanError) -> String {
    match error {
        OdsScanError::Ours(message) => format!("ours: {message}"),
        OdsScanError::Library(message) => format!("library: {message}"),
    }
}

#[test]
fn one_scan_gives_the_extents_and_the_texts_of_two() {
    let text = r#"<table:table-cell office:value-type="string"><text:p>ab<text:s text:c="3"/>&amp;</text:p></table:table-cell>"#;
    let number = r#"<table:table-cell office:value-type="float" office:value="1" table:number-columns-repeated="3"/>"#;
    let xml = [
        table(&row(2, &[text, number].concat())),
        r#"<table:table table:name="T"/>"#.to_string(),
        table(&row(1, number)),
    ]
    .concat();
    let (sheets, texts) = ods_sheets_and_texts(xml.as_bytes()).unwrap();
    let counts = |texts: Vec<_>| -> Vec<_> {
        texts
            .into_iter()
            .map(|text: crate::read::dimensions::ods_text::OdsSheetText| {
                (text.bytes, text.largest, text.strings, text.formulas)
            })
            .collect()
    };
    assert_eq!(sheets, ods_sheets(xml.as_bytes()).unwrap());
    assert_eq!(
        sheets,
        [
            ("S".into(), (2, 4)),
            ("T".into(), (0, 1)),
            ("S".into(), (1, 3))
        ]
    );
    let texts = counts(texts.unwrap());
    assert_eq!(texts, counts(ods_text_bytes(xml.as_bytes()).unwrap()));
    assert_eq!(texts, [(18, 9, 2, 0), (0, 0, 0, 0), (0, 0, 0, 0)]);
}

#[test]
fn an_attribute_before_a_damaged_one_is_read_and_a_missing_one_reports_the_damage() {
    let xml = table(&row(1, DAMAGED_CELL));
    let (sheets, texts) = ods_sheets_and_texts(xml.as_bytes()).unwrap();
    assert_eq!(sheets, [("S".into(), (1, 2))]);
    let alone = message(ods_text_bytes(xml.as_bytes()).err().unwrap());
    assert!(alone.starts_with("library: "), "{alone}");
    assert_eq!(message(texts.err().unwrap()), alone);
}

#[test]
fn an_error_of_the_extents_is_reported_before_an_earlier_one_of_the_texts() {
    let xml = table(&[row(1, DAMAGED_CELL), table("")].concat());
    let error = ods_sheets_and_texts(xml.as_bytes()).err().unwrap();
    assert_eq!(
        message(error),
        "ours: nested table elements are not supported"
    );
}

#[test]
fn a_sheet_outside_the_grid_is_reported_before_an_error_of_the_texts() {
    let directory = tempfile::tempdir().unwrap();
    let refusal = |repeat| {
        let path = directory.path().join("sheet.ods");
        write_ods(&path, &table(&row(repeat, DAMAGED_CELL)), 0, "");
        check_ods_document(&path, 2 * 1024 * 1024 * 1024).unwrap_err()
    };
    assert!(matches!(refusal(1), IqlebError::ReadFailed { .. }));
    assert!(matches!(
        refusal(u64::from(MAX_EXCEL_ROWS) + 1),
        IqlebError::InvalidData { .. }
    ));
}

#[test]
fn a_damaged_space_run_is_an_error_only_inside_a_cell() {
    let run = "<text:s style=plain/>";
    let cell = format!("<table:table-cell>{run}</table:table-cell>");
    assert!(ods_text_bytes(table(run).as_bytes()).is_ok());
    assert!(ods_text_bytes(table(&row(1, &cell)).as_bytes()).is_err());
}
