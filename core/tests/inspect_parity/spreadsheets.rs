use std::io::Write;
use std::path::{Path, PathBuf};

use iqleb_core::{convert, ConvertOptions, CsvOptions, InputFormat, OutputFormat, SheetSelector};
use rust_xlsxwriter::{ExcelDateTime, Format, Workbook};
use tempfile::TempDir;
use zip::write::SimpleFileOptions;

use crate::support::{assert_table_parity, inspected, names};

const SHEETS: [&str; 4] = ["Stock", "Gaps & <Signs>", "Header only", "Blank"];

fn xlsx() -> (TempDir, PathBuf) {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("book.xlsx");
    let mut book = Workbook::new();
    let date = Format::new().set_num_format("yyyy-mm-dd");
    let stock = book.add_worksheet().set_name(SHEETS[0]).expect("name");
    stock
        .write_row(0, 0, ["item", "count", "price", "sold", "when"])
        .expect("header");
    for row in 1..=15u32 {
        stock.write(row, 0, format!("item {row}")).expect("cell");
        stock.write(row, 1, row).expect("cell");
        stock.write(row, 2, f64::from(row) * 1.25).expect("cell");
        stock.write(row, 3, row % 2 == 0).expect("cell");
        stock
            .write_datetime_with_format(
                row,
                4,
                ExcelDateTime::from_ymd(2024, 1, row as u8).expect("date"),
                &date,
            )
            .expect("cell");
    }
    let gaps = book.add_worksheet().set_name(SHEETS[1]).expect("name");
    gaps.write_row(2, 1, ["a", "b", "c"]).expect("header");
    gaps.write(3, 1, "x").expect("cell");
    gaps.write(6, 3, 4).expect("cell");
    let header = book.add_worksheet().set_name(SHEETS[2]).expect("name");
    header.write_row(0, 0, ["p", "q"]).expect("header");
    book.add_worksheet().set_name(SHEETS[3]).expect("name");
    book.save(&path).expect("save");
    (dir, path)
}

fn ods_cell(value: &str) -> String {
    if value.is_empty() {
        "<table:table-cell/>".to_owned()
    } else if value.parse::<f64>().is_ok() {
        format!("<table:table-cell office:value-type=\"float\" office:value=\"{value}\"><text:p>{value}</text:p></table:table-cell>")
    } else {
        format!("<table:table-cell office:value-type=\"string\"><text:p>{value}</text:p></table:table-cell>")
    }
}

fn ods_table(name: &str, rows: &[&[&str]]) -> String {
    let rows: String = rows
        .iter()
        .map(|row| {
            let cells: String = row.iter().map(|value| ods_cell(value)).collect();
            format!("<table:table-row>{cells}</table:table-row>")
        })
        .collect();
    format!("<table:table table:name=\"{name}\">{rows}</table:table>")
}

fn ods() -> (TempDir, PathBuf) {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("book.ods");
    let tables = [
        ods_table(
            "First",
            &[&["k", "v"], &["a", "1"], &["b", ""], &["c", "3"]],
        ),
        ods_table("Second", &[&["x", "y", "z"], &["1", "2", "3"]]),
        ods_table("Header only", &[&["p"]]),
    ]
    .concat();
    let content = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?><office:document-content xmlns:office=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\" xmlns:table=\"urn:oasis:names:tc:opendocument:xmlns:table:1.0\" xmlns:text=\"urn:oasis:names:tc:opendocument:xmlns:text:1.0\" office:version=\"1.2\"><office:body><office:spreadsheet>{tables}</office:spreadsheet></office:body></office:document-content>"
    );
    let manifest = "<?xml version=\"1.0\" encoding=\"UTF-8\"?><manifest:manifest xmlns:manifest=\"urn:oasis:names:tc:opendocument:xmlns:manifest:1.0\" manifest:version=\"1.2\"><manifest:file-entry manifest:full-path=\"/\" manifest:media-type=\"application/vnd.oasis.opendocument.spreadsheet\"/><manifest:file-entry manifest:full-path=\"content.xml\" manifest:media-type=\"text/xml\"/></manifest:manifest>";
    let mut zip = zip::ZipWriter::new(std::fs::File::create(&path).expect("create"));
    let stored = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    for (name, body) in [
        ("mimetype", "application/vnd.oasis.opendocument.spreadsheet"),
        ("content.xml", content.as_str()),
        ("META-INF/manifest.xml", manifest),
    ] {
        zip.start_file(name, stored).expect("entry");
        zip.write_all(body.as_bytes()).expect("body");
    }
    zip.finish().expect("finish");
    (dir, path)
}

fn shapes(input: &Path, format: InputFormat, sheets: &[&str]) -> Vec<(usize, usize)> {
    let csv = CsvOptions::default();
    let default = inspected(input, &csv, None);
    assert_eq!(default.format, format);
    assert_eq!(default.sheet_names, sheets);
    assert_eq!(default.inspected_sheet.as_deref(), Some(sheets[0]));
    assert_table_parity(input, &csv, None);
    sheets
        .iter()
        .filter(|name| **name != "Blank")
        .map(|name| {
            let (info, table) = assert_table_parity(input, &csv, Some(name));
            assert_eq!(info.inspected_sheet.as_deref(), Some(*name));
            assert_eq!(info.sheet_names, sheets);
            assert_eq!(info.row_count, Some(table.objects.len() as u64));
            (table.header.len(), table.objects.len())
        })
        .collect()
}

fn assert_rewritten_sheets_report_alike(input: &Path, to: OutputFormat, sheets: &[&str]) {
    let csv = CsvOptions::default();
    for name in sheets {
        let dir = tempfile::tempdir().expect("temp dir");
        let output = dir.path().join(format!("one.{}", to.extension()));
        let options = ConvertOptions {
            to,
            sheet: Some(SheetSelector::Name((*name).to_owned())),
            ..Default::default()
        };
        let report = convert(input, &output, &options, |_| {}).expect("convert");
        let source = inspected(input, &csv, Some(name));
        let written = inspected(&output, &csv, None);
        assert_eq!(written.sheet_names.len(), 1);
        assert_eq!(names(&written), names(&source));
        assert_eq!(written.row_count, source.row_count);
        assert_eq!(source.row_count, Some(report.rows));
    }
}

#[test]
fn xlsx_reports_every_sheet_with_the_shape_it_converts() {
    let (_dir, input) = xlsx();
    assert_eq!(
        shapes(&input, InputFormat::Xlsx, &SHEETS),
        [(5, 15), (3, 4), (2, 0)]
    );
}

#[test]
fn xlsx_sheets_rewritten_as_ods_report_alike() {
    let (_dir, input) = xlsx();
    assert_rewritten_sheets_report_alike(&input, OutputFormat::Ods, &SHEETS[..3]);
}

#[test]
fn ods_reports_every_sheet_with_the_shape_it_converts() {
    let (_dir, input) = ods();
    assert_eq!(
        shapes(
            &input,
            InputFormat::Ods,
            &["First", "Second", "Header only"]
        ),
        [(2, 3), (3, 1), (1, 0)]
    );
}

#[test]
fn ods_sheets_rewritten_as_xlsx_report_alike() {
    let (_dir, input) = ods();
    assert_rewritten_sheets_report_alike(
        &input,
        OutputFormat::Xlsx,
        &["First", "Second", "Header only"],
    );
}
