use crate::common::ods_book::stored;
use iqleb_core::{convert, inspect, ConvertOptions, OutputFormat};
use rust_xlsxwriter::{Format, Workbook};
use std::path::{Path, PathBuf};

fn jsonl(book: &Path) -> Vec<String> {
    let output = book.with_extension("jsonl");
    let options = ConvertOptions {
        to: OutputFormat::Jsonl,
        ..Default::default()
    };
    let report = convert(book, &output, &options, |_| {}).unwrap();
    assert!(report.note_details.is_empty(), "{:?}", report.note_details);
    std::fs::read_to_string(output)
        .unwrap()
        .lines()
        .map(str::to_string)
        .collect()
}

fn ods(dir: &Path, rows: &str) -> PathBuf {
    let content = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0" xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0" office:version="1.3"><office:body><office:spreadsheet><table:table table:name="S">{rows}</table:table></office:spreadsheet></office:body></office:document-content>"#
    );
    stored(dir, "book.ods", content)
}

fn ods_column(dir: &Path, cells: &[(&str, &str)]) -> PathBuf {
    let rows: String = cells
        .iter()
        .map(|(value, shown)| {
            format!(
                r#"<table:table-row><table:table-cell office:value-type="float" office:value="{value}">{shown}</table:table-cell></table:table-row>"#
            )
        })
        .collect();
    ods(
        dir,
        &format!(
            r#"<table:table-row><table:table-cell office:value-type="string"><text:p>v</text:p></table:table-cell></table:table-row>{rows}"#
        ),
    )
}

#[test]
fn xlsx_codes_keep_their_zeros_and_their_neighbours_keep_their_values() {
    let dir = tempfile::tempdir().unwrap();
    let book = dir.path().join("book.xlsx");
    let mut workbook = Workbook::new();
    let sheet = workbook.add_worksheet();
    let zip_code = Format::new().set_num_format("00000");
    sheet.write_row(0, 0, ["zip", "wide", "plain"]).unwrap();
    for (row, value) in [2134.0, 90210.0, 12.5].iter().enumerate() {
        let row = row as u32 + 1;
        sheet
            .write_number_with_format(row, 0, *value, &zip_code)
            .unwrap();
        sheet
            .write_number_with_format(row, 1, 10000.0 + f64::from(row), &zip_code)
            .unwrap();
        sheet.write_number(row, 2, f64::from(row)).unwrap();
    }
    workbook.save(&book).unwrap();

    assert_eq!(
        jsonl(&book),
        [
            r#"{"zip":"02134","wide":10001,"plain":1}"#,
            r#"{"zip":"90210","wide":10002,"plain":2}"#,
            r#"{"zip":"12.5","wide":10003,"plain":3}"#,
        ]
    );
    let types: Vec<String> = inspect(&book, None)
        .unwrap()
        .columns
        .iter()
        .map(|column| column.ui_type.to_string())
        .collect();
    assert_eq!(types, ["string", "integer", "integer"]);
}

#[test]
fn an_xlsx_header_number_keeps_its_zeros() {
    let dir = tempfile::tempdir().unwrap();
    let book = dir.path().join("book.xlsx");
    let mut workbook = Workbook::new();
    let sheet = workbook.add_worksheet();
    sheet
        .write_number_with_format(0, 0, 1.0, &Format::new().set_num_format("00"))
        .unwrap();
    sheet.write_number(1, 0, 5.0).unwrap();
    workbook.save(&book).unwrap();
    assert_eq!(jsonl(&book), [r#"{"01":5}"#]);
}

#[test]
fn ods_codes_keep_the_zeros_the_cell_shows() {
    let dir = tempfile::tempdir().unwrap();
    let longest = format!("{}1", "0".repeat(31));
    let longest_shown = format!("<text:p>{longest}</text:p>");
    let longest_row = format!(r#"{{"v":"{longest}"}}"#);
    let book = ods_column(
        dir.path(),
        &[
            ("1", &longest_shown),
            ("123", "<text:p>00123</text:p>"),
            ("-7", "<text:p>-007</text:p>"),
            ("0", "<text:p>000</text:p>"),
            ("90210", "<text:p>90210</text:p>"),
            (
                "5",
                "<office:annotation><text:p>9</text:p></office:annotation><text:p>05</text:p>",
            ),
            ("123", "<text:p>&#48;0123</text:p>"),
            ("123", "<text:p><![CDATA[00123]]></text:p>"),
            (
                "123",
                r#"<draw:frame><svg:title>logo</svg:title></draw:frame><text:p>00123</text:p>"#,
            ),
        ],
    );
    assert_eq!(
        jsonl(&book),
        [
            longest_row.as_str(),
            r#"{"v":"00123"}"#,
            r#"{"v":"-007"}"#,
            r#"{"v":"000"}"#,
            r#"{"v":"90210"}"#,
            r#"{"v":"05"}"#,
            r#"{"v":"00123"}"#,
            r#"{"v":"00123"}"#,
            r#"{"v":"00123"}"#,
        ]
    );
}

#[test]
fn an_ods_number_whose_shown_text_is_not_its_padded_value_stays_a_number() {
    let dir = tempfile::tempdir().unwrap();
    let too_long = format!("<text:p>{}1</text:p>", "0".repeat(32));
    let book = ods_column(
        dir.path(),
        &[
            ("123.4", "<text:p>00123</text:p>"),
            ("124", "<text:p>00123</text:p>"),
            ("7.5", "<text:p>007.50</text:p>"),
            ("7", "<text:p>007.0</text:p>"),
            ("12345678", "<text:p>012-34-5678</text:p>"),
            ("0", "<text:p>0</text:p>"),
            ("1", &too_long),
            ("3", ""),
            (
                "123",
                "<draw:custom-shape><text:p>00</text:p></draw:custom-shape><text:p>123</text:p>",
            ),
            ("123", r#"<text:p>00<text:s text:c="3"/>123</text:p>"#),
            ("123", "<text:p>00</text:p><text:p>123</text:p>"),
        ],
    );
    assert_eq!(
        jsonl(&book),
        [
            r#"{"v":123.4}"#,
            r#"{"v":124.0}"#,
            r#"{"v":7.5}"#,
            r#"{"v":7.0}"#,
            r#"{"v":12345678.0}"#,
            r#"{"v":0.0}"#,
            r#"{"v":1.0}"#,
            r#"{"v":3.0}"#,
            r#"{"v":123.0}"#,
            r#"{"v":123.0}"#,
            r#"{"v":123.0}"#,
        ]
    );
}

#[test]
fn repeated_ods_cells_all_keep_their_zeros() {
    let dir = tempfile::tempdir().unwrap();
    let book = ods(
        dir.path(),
        r#"<table:table-row><table:table-cell office:value-type="string"><text:p>a</text:p></table:table-cell><table:table-cell office:value-type="string"><text:p>b</text:p></table:table-cell></table:table-row><table:table-row table:number-rows-repeated="2"><table:table-cell table:number-columns-repeated="2" office:value-type="float" office:value="7"><text:p>007</text:p></table:table-cell></table:table-row>"#,
    );
    assert_eq!(jsonl(&book), [r#"{"a":"007","b":"007"}"#; 2]);
}

#[test]
fn an_unknown_entity_in_an_ods_number_leaves_the_other_cells_corrected() {
    let dir = tempfile::tempdir().unwrap();
    let book = ods_column(
        dir.path(),
        &[
            ("5", "<text:p>&unknown;</text:p>"),
            ("7", "<text:p>007</text:p>"),
        ],
    );
    assert_eq!(jsonl(&book), [r#"{"v":"5"}"#, r#"{"v":"007"}"#]);
}

#[test]
fn an_unreadable_space_count_in_an_ods_number_leaves_the_other_cells_corrected() {
    let dir = tempfile::tempdir().unwrap();
    for count in ["x", "-1", ""] {
        let shown = format!(r#"<text:p>005<text:s text:c="{count}"/></text:p>"#);
        let book = ods_column(dir.path(), &[("5", &shown), ("7", "<text:p>007</text:p>")]);
        assert_eq!(
            jsonl(&book),
            [r#"{"v":"005"}"#, r#"{"v":"007"}"#],
            "{count}"
        );
    }
}

#[test]
fn codes_saved_by_libreoffice_keep_their_zeros() {
    let fixtures =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/zero-padding-libreoffice");
    for name in ["codes.ods", "codes.xlsx"] {
        let dir = tempfile::tempdir().unwrap();
        let book = dir.path().join(name);
        std::fs::copy(fixtures.join(name), &book).unwrap();
        assert_eq!(
            jsonl(&book),
            [
                r#"{"code":"00123"}"#,
                r#"{"code":"90210"}"#,
                r#"{"code":"-00007"}"#,
                r#"{"code":"00000"}"#,
                r#"{"code":"12.5"}"#,
            ],
            "{name}"
        );
    }
}
