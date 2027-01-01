use crate::common::ods_book::stored;
use crate::common::options::options_for;
use iqleb_core::{
    convert, inspect_with, sheet_names, sheets, ConvertOptions, CsvOptions, OutputFormat,
    SheetSelector,
};

const NO_TABLES: &str = r#"<?xml version="1.0" encoding="UTF-8"?><office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0" office:version="1.2"><office:body><office:spreadsheet></office:spreadsheet></office:body></office:document-content>"#;

fn refusal(name: &str, content: &[u8]) -> String {
    let dir = tempfile::tempdir().unwrap();
    let book = stored(dir.path(), name, content);
    let output = dir.path().join("out.csv");
    let options = options_for(OutputFormat::Csv);
    let message = convert(&book, &output, &options, |_| {})
        .unwrap_err()
        .to_string();
    assert!(!output.exists());
    portable(message, dir.path())
}

fn portable(message: String, dir: &std::path::Path) -> String {
    message
        .replace(&dir.display().to_string(), "<dir>")
        .replace('\\', "/")
}

#[test]
fn a_truncated_content_part_keeps_its_syntax_error() {
    let message = refusal("half.ods", &NO_TABLES.as_bytes()[..120]);
    assert!(
        message.starts_with("Failed while reading '<dir>/half.ods': content.xml: syntax error"),
        "{message}"
    );
}

#[test]
fn xml_that_is_not_a_spreadsheet_document_keeps_the_sheet_index_message() {
    assert_eq!(
        refusal("other.ods", b"<a/>"),
        "Sheet index 0 is out of range — this workbook has 0 sheets."
    );
}

#[test]
fn a_valid_workbook_without_tables_keeps_the_sheet_index_message() {
    assert_eq!(
        refusal("none.ods", NO_TABLES.as_bytes()),
        "Sheet index 0 is out of range — this workbook has 0 sheets."
    );
}

#[test]
fn a_byte_order_mark_does_not_hide_a_valid_workbook_without_tables() {
    let mut content = b"\xEF\xBB\xBF".to_vec();
    content.extend_from_slice(NO_TABLES.as_bytes());
    assert_eq!(
        refusal("bom.ods", &content),
        "Sheet index 0 is out of range — this workbook has 0 sheets."
    );
}

const DAMAGED: [(&str, &[u8], &str); 6] = [
    ("empty.ods", b"", "the part is empty"),
    ("blank.ods", b" \n\t\r\n", "the part is empty"),
    ("bomonly.ods", b"\xEF\xBB\xBF", "the part is empty"),
    ("nul-byte.ods", b"\0", "the part is not an XML document"),
    (
        "garbage.ods",
        b"not xml at all",
        "the part is not an XML document",
    ),
    (
        "text.ods",
        b"\xEF\xBB\xBFplain text",
        "the part is not an XML document",
    ),
];

fn selected_refusal(name: &str, content: &[u8], selector: &SheetSelector) -> String {
    let dir = tempfile::tempdir().unwrap();
    let book = stored(dir.path(), name, content);
    let options = ConvertOptions {
        to: OutputFormat::Csv,
        sheet: Some(selector.clone()),
        ..Default::default()
    };
    let message = convert(&book, &dir.path().join("out.csv"), &options, |_| {})
        .unwrap_err()
        .to_string();
    portable(message, dir.path())
}

fn inspected_refusal(name: &str, content: &[u8], selector: Option<&SheetSelector>) -> String {
    let dir = tempfile::tempdir().unwrap();
    let book = stored(dir.path(), name, content);
    let message = inspect_with(&book, selector, &CsvOptions::default())
        .unwrap_err()
        .to_string();
    portable(message, dir.path())
}

fn listing_refusals(name: &str, content: &[u8]) -> [String; 2] {
    let dir = tempfile::tempdir().unwrap();
    let book = stored(dir.path(), name, content);
    [
        portable(sheets(&book).unwrap_err().to_string(), dir.path()),
        portable(sheet_names(&book).unwrap_err().to_string(), dir.path()),
    ]
}

#[test]
fn every_sheet_selection_of_a_damaged_content_part_names_the_file_and_the_part() {
    let selectors = [
        SheetSelector::Index(1),
        SheetSelector::Numeric {
            text: "1".into(),
            index: 1,
        },
        SheetSelector::Name("B".into()),
    ];
    for (name, content, problem) in DAMAGED {
        let expected = format!("Failed while reading '<dir>/{name}': content.xml: {problem}");
        for selector in &selectors {
            assert_eq!(selected_refusal(name, content, selector), expected);
            assert_eq!(inspected_refusal(name, content, Some(selector)), expected);
        }
        assert_eq!(inspected_refusal(name, content, None), expected);
        assert_eq!(refusal(name, content), expected);
    }
}

#[test]
fn listing_the_sheets_of_a_damaged_content_part_names_the_file_and_the_part() {
    for (name, content, problem) in DAMAGED {
        let expected = format!("Failed while reading '<dir>/{name}': content.xml: {problem}");
        assert_eq!(
            listing_refusals(name, content),
            [expected.clone(), expected]
        );
    }
}

#[test]
fn a_workbook_without_tables_keeps_its_listing_and_selection_messages() {
    let mut with_bom = b"\xEF\xBB\xBF".to_vec();
    with_bom.extend_from_slice(NO_TABLES.as_bytes());
    let kept: [(&str, &[u8]); 4] = [
        ("none.ods", NO_TABLES.as_bytes()),
        ("bom.ods", &with_bom),
        ("other.ods", b"<a/>"),
        ("half.ods", &NO_TABLES.as_bytes()[..120]),
    ];
    for (name, content) in kept {
        let dir = tempfile::tempdir().unwrap();
        let book = stored(dir.path(), name, content);
        if name == "half.ods" {
            assert!(sheets(&book)
                .unwrap_err()
                .to_string()
                .contains("content.xml: syntax error"));
            continue;
        }
        assert!(sheets(&book).unwrap().is_empty());
        assert!(sheet_names(&book).unwrap().is_empty());
        assert_eq!(
            selected_refusal(name, content, &SheetSelector::Index(1)),
            "Sheet index 1 is out of range — this workbook has 0 sheets."
        );
        assert_eq!(
            selected_refusal(name, content, &SheetSelector::Name("B".into())),
            "Sheet 'B' not found. This workbook contains: ."
        );
        assert_eq!(
            inspected_refusal(name, content, Some(&SheetSelector::Index(1))),
            "Sheet index 1 is out of range — this workbook has 0 sheets."
        );
    }
}
