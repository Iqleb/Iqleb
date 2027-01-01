use crate::common;

use common::ods_book::deflated;
use common::schema_of;
use iqleb_core::{convert, inspect, ConvertOptions, OutputFormat, SheetSelector};
use std::io::Write;
use std::path::{Path, PathBuf};
use zip::write::SimpleFileOptions;
use zip::CompressionMethod;

const LOOKUP_CSV: &str = "code,rate\nA,0.1\n";
const ORDERS_CSV: &str = "order,total\n1,9.5\n";

fn stage(dir: &Path, name: &str) -> PathBuf {
    let staged = dir.join(name);
    std::fs::copy(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/hidden-sheets")
            .join(name),
        &staged,
    )
    .expect("copy fixture");
    staged
}

fn inline(reference: &str, value: &str) -> String {
    format!(r#"<c r="{reference}" t="inlineStr"><is><t>{value}</t></is></c>"#)
}

fn numeric(reference: &str, value: &str) -> String {
    format!(r#"<c r="{reference}"><v>{value}</v></c>"#)
}

fn worksheet(first: [String; 2], second: [String; 2]) -> String {
    format!(
        r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData><row r="1">{}{}</row><row r="2">{}{}</row></sheetData></worksheet>"#,
        first[0], first[1], second[0], second[1]
    )
}

fn write_xlsx(dir: &Path, name: &str, state: &str) -> PathBuf {
    let path = dir.join(name);
    let mut zip = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    let workbook = format!(
        r#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="lookup" sheetId="1" state="{state}" r:id="rId1"/><sheet name="Orders" sheetId="2" r:id="rId2"/></sheets></workbook>"#
    );
    let parts = [
        (
            "_rels/.rels",
            r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/></Relationships>"#.to_string(),
        ),
        ("xl/workbook.xml", workbook),
        (
            "xl/_rels/workbook.xml.rels",
            r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet2.xml"/></Relationships>"#.to_string(),
        ),
        (
            "xl/worksheets/sheet1.xml",
            worksheet(
                [inline("A1", "code"), inline("B1", "rate")],
                [inline("A2", "A"), numeric("B2", "0.1")],
            ),
        ),
        (
            "xl/worksheets/sheet2.xml",
            worksheet(
                [inline("A1", "order"), inline("B1", "total")],
                [numeric("A2", "1"), numeric("B2", "9.5")],
            ),
        ),
    ];
    for (entry, body) in parts {
        zip.start_file(entry, options).unwrap();
        zip.write_all(body.as_bytes()).unwrap();
    }
    zip.finish().unwrap();
    path
}

fn ods_text(value: &str) -> String {
    format!(
        r#"<table:table-cell office:value-type="string"><text:p>{value}</text:p></table:table-cell>"#
    )
}

fn ods_number(value: &str) -> String {
    format!(
        r#"<table:table-cell office:value-type="float" office:value="{value}"><text:p>{value}</text:p></table:table-cell>"#
    )
}

fn ods_table(name: &str, style: &str, header: [&str; 2], row: [String; 2]) -> String {
    format!(
        r#"<table:table table:name="{name}"{style}><table:table-row>{}{}</table:table-row><table:table-row>{}{}</table:table-row></table:table>"#,
        ods_text(header[0]),
        ods_text(header[1]),
        row[0],
        row[1]
    )
}

fn write_ods(dir: &Path, name: &str) -> PathBuf {
    let content = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" office:version="1.2"><office:automatic-styles><style:style style:name="ta_hidden" style:family="table"><style:table-properties table:display="false"/></style:style></office:automatic-styles><office:body><office:spreadsheet>{}{}</office:spreadsheet></office:body></office:document-content>"#,
        ods_table(
            "lookup",
            r#" table:style-name="ta_hidden""#,
            ["code", "rate"],
            [ods_text("A"), ods_number("0.1")],
        ),
        ods_table(
            "Orders",
            "",
            ["order", "total"],
            [ods_number("1"), ods_number("9.5")],
        ),
    );
    deflated(dir, name, content)
}

fn workbooks(dir: &Path) -> Vec<(&'static str, PathBuf)> {
    vec![
        (
            "hidden xlsx",
            write_xlsx(dir, "hidden_first.xlsx", "hidden"),
        ),
        (
            "very hidden xlsx",
            write_xlsx(dir, "very_hidden_first.xlsx", "veryHidden"),
        ),
        ("hidden xls", stage(dir, "hidden_first.xls")),
        ("very hidden xls", stage(dir, "very_hidden_first.xls")),
        ("hidden ods", write_ods(dir, "hidden_first.ods")),
    ]
}

fn csv_of(book: &Path, sheet: Option<SheetSelector>) -> String {
    let output = book.with_extension("csv");
    let options = ConvertOptions {
        to: OutputFormat::Csv,
        sheet,
        ..Default::default()
    };
    convert(book, &output, &options, |_| {}).expect("convert");
    std::fs::read_to_string(output).expect("read CSV output")
}

#[test]
fn without_a_selector_the_first_visible_worksheet_is_converted() {
    let dir = tempfile::tempdir().unwrap();
    for (label, book) in workbooks(dir.path()) {
        assert_eq!(csv_of(&book, None), ORDERS_CSV, "{label}");
        let info = inspect(&book, None).unwrap_or_else(|error| panic!("{label}: {error}"));
        let columns: Vec<String> = schema_of(&info).into_iter().map(|(name, _)| name).collect();
        assert_eq!(columns, ["order", "total"], "{label}");
    }
}

#[test]
fn a_hidden_sheet_is_still_reachable_by_index_and_by_name() {
    let dir = tempfile::tempdir().unwrap();
    for (label, book) in workbooks(dir.path()) {
        let by_index = csv_of(&book, Some(SheetSelector::Index(0)));
        assert_eq!(by_index, LOOKUP_CSV, "{label}");
        let by_name = csv_of(&book, Some(SheetSelector::Name("lookup".into())));
        assert_eq!(by_name, LOOKUP_CSV, "{label}");
        let visible = csv_of(&book, Some(SheetSelector::Index(1)));
        assert_eq!(visible, ORDERS_CSV, "{label}");
    }
}

#[test]
fn the_listing_flags_hidden_sheets_and_keeps_every_name() {
    let dir = tempfile::tempdir().unwrap();
    for (label, book) in workbooks(dir.path()) {
        let sheets = iqleb_core::sheets(&book).unwrap();
        let listed: Vec<(&str, bool)> = sheets
            .iter()
            .map(|sheet| (sheet.name.as_str(), sheet.hidden))
            .collect();
        assert_eq!(listed, [("lookup", true), ("Orders", false)], "{label}");
        let names = iqleb_core::sheet_names(&book).unwrap();
        assert_eq!(names, ["lookup", "Orders"], "{label}");
    }
}
