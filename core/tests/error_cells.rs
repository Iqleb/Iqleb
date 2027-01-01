use crate::common::ods_book::stored;
use iqleb_core::{convert, ConvertOptions, OutputFormat, SheetSelector};
use std::path::{Path, PathBuf};

const EMPTY: &str = "<table:table-cell/>";
const COVERED: &str = "<table:covered-table-cell/>";
const LIBREOFFICE_ERROR: &str = r#"<table:table-cell office:value-type="string" office:string-value="" calcext:value-type="error"><text:p>#N/A</text:p></table:table-cell>"#;

fn jsonl_lines(book: &Path, sheet: Option<SheetSelector>) -> Vec<String> {
    let output = book.with_extension("jsonl");
    let options = ConvertOptions {
        to: OutputFormat::Jsonl,
        sheet,
        ..Default::default()
    };
    convert(book, &output, &options, |_| {})
        .unwrap_or_else(|error| panic!("{}: {error}", book.display()));
    std::fs::read_to_string(output)
        .unwrap()
        .lines()
        .map(str::to_owned)
        .collect()
}

fn text(value: &str) -> String {
    format!(
        r#"<table:table-cell office:value-type="string" office:string-value="{value}"><text:p>{value}</text:p></table:table-cell>"#
    )
}

fn number(value: u32) -> String {
    format!(
        r#"<table:table-cell office:value-type="float" office:value="{value}"><text:p>{value}</text:p></table:table-cell>"#
    )
}

fn error(code: &str, columns: u32) -> String {
    format!(
        r#"<table:table-cell table:number-columns-repeated="{columns}" office:value-type="error" office:string-value="{code}" table:formula="of:=NA()"><text:p>{code}</text:p></table:table-cell>"#
    )
}

fn row(rows: u64, cells: &[&str]) -> String {
    format!(
        r#"<table:table-row table:number-rows-repeated="{rows}">{}</table:table-row>"#,
        cells.concat()
    )
}

fn hand_built_ods(dir: &Path, tables: &str) -> PathBuf {
    let content = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:calcext="urn:org:documentfoundation:names:experimental:calc:xmlns:calcext:1.0" office:version="1.2"><office:body><office:spreadsheet>{tables}</office:spreadsheet></office:body></office:document-content>"#
    );
    stored(dir, "hand_built.ods", content)
}

#[test]
fn error_cells_convert_to_null_from_every_workbook_format() {
    let dir = tempfile::tempdir().unwrap();
    for name in ["errors.xlsx", "errors.xls", "errors.xlsb", "errors.ods"] {
        let book = dir.path().join(name);
        std::fs::copy(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("tests/fixtures/error-cells")
                .join(name),
            &book,
        )
        .expect("copy fixture");
        assert_eq!(
            jsonl_lines(&book, None),
            [
                r##"{"id":1,"err":10,"column_3":"#N/A"}"##,
                r##"{"id":2,"err":null,"column_3":"#DIV/0!"}"##,
                r#"{"id":3,"err":null,"column_3":"text"}"#,
                r#"{"id":4,"err":null,"column_3":"text"}"#,
                r#"{"id":5,"err":null,"column_3":"text"}"#,
                r#"{"id":6,"err":null,"column_3":"text"}"#,
                r#"{"id":7,"err":null,"column_3":"text"}"#,
                r#"{"id":8,"err":null,"column_3":"text"}"#,
                r#"{"id":9,"err":null,"column_3":"text"}"#,
            ],
            "{name}"
        );
    }
}

#[test]
fn ods_error_cells_become_null_where_calamine_placed_them() {
    let dir = tempfile::tempdir().unwrap();
    let data = [
        r#"<table:table table:name="data">"#,
        &row(1, &[EMPTY]),
        "<table:table-header-rows>",
        &row(1, &[EMPTY, &text("id"), &text("err"), &text("note")]),
        "</table:table-header-rows>",
        &row(1, &[EMPTY, &number(1), &error("#DIV/0!", 1), &text("#N/A")]),
        &row(2, &[EMPTY, &number(2), &error("#N/A", 1), &text("y")]),
        &row(1, &[EMPTY, &number(3), LIBREOFFICE_ERROR, &text("x")]),
        &row(1, &[COVERED, &number(4), &error("#VALUE!", 2)]),
        "</table:table>",
    ]
    .concat();
    let other = [
        r#"<table:table table:name="other">"#,
        &row(1, &[&text("code")]),
        &row(1, &[&error("#REF!", 1)]),
        &row(1, &[&text("#REF!")]),
        &row(u64::MAX, &[EMPTY]),
        &row(u64::MAX, &[EMPTY]),
        "</table:table>",
    ]
    .concat();
    let book = hand_built_ods(dir.path(), &(data + &other));

    assert_eq!(
        jsonl_lines(&book, None),
        [
            r##"{"id":1,"err":null,"note":"#N/A"}"##,
            r#"{"id":2,"err":null,"note":"y"}"#,
            r#"{"id":2,"err":null,"note":"y"}"#,
            r#"{"id":3,"err":null,"note":"x"}"#,
            r#"{"id":4,"err":null,"note":null}"#,
        ]
    );
    assert_eq!(
        jsonl_lines(&book, Some(SheetSelector::Name("other".into()))),
        [r#"{"code":null}"#, r##"{"code":"#REF!"}"##]
    );
}
