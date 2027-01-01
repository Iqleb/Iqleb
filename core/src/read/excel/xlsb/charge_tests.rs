use super::{normalize_io, write_header, Failure, BEGIN_SHEET};
use crate::read::dimensions::{text_cell_size, text_width_size, TextCell};
use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};
use zip::write::SimpleFileOptions;
use zip::ZipWriter;

const CELL_ST: u16 = 0x06;
const CELL_ISST: u16 = 0x07;
const ROW: u16 = 0x00;
const END_SHEET_DATA: u16 = 0x92;
const SST_ITEM: u16 = 0x13;

pub(super) fn record(typ: u16, body: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    write_header(&mut out, typ, body.len()).unwrap();
    out.extend_from_slice(body);
    out
}

pub(super) fn wide(text: &str) -> Vec<u8> {
    let units: Vec<u16> = text.encode_utf16().collect();
    let mut out = (units.len() as u32).to_le_bytes().to_vec();
    out.extend(units.iter().flat_map(|unit| unit.to_le_bytes()));
    out
}

fn sheet_of(cells: impl Iterator<Item = Vec<u8>>) -> Vec<u8> {
    let mut sheet = BEGIN_SHEET.to_vec();
    sheet.push(0);
    for (row, cell) in cells.enumerate() {
        sheet.extend(record(ROW, &(row as u32).to_le_bytes()));
        sheet.extend(cell);
    }
    sheet.extend(record(END_SHEET_DATA, &[]));
    sheet
}

pub(super) fn sheet(rows: u32, columns: u32, cell: impl Fn(u32) -> Vec<u8>) -> Vec<u8> {
    sheet_of((0..rows).map(|_| (0..columns).flat_map(&cell).collect::<Vec<u8>>()))
}

fn grid_sheet(rows: u32, columns: u32, text: &str) -> Vec<u8> {
    sheet(rows, columns, |column| {
        let body = [column.to_le_bytes().to_vec(), vec![0; 4], wide(text)].concat();
        record(CELL_ST, &body)
    })
}

pub(super) fn text_sheet(cells: u32, text: &str) -> Vec<u8> {
    grid_sheet(cells, 1, text)
}

fn reference_sheet(cells: u32) -> Vec<u8> {
    sheet_of((0..cells).map(|_| record(CELL_ISST, &[0; 12])))
}

fn table_of(items: &[&str]) -> Vec<u8> {
    let mut table = Vec::new();
    for text in items {
        table.extend(record(SST_ITEM, &[vec![0], wide(text)].concat()));
    }
    table
}

pub(super) fn package(dir: &Path, parts: &[(&str, Vec<u8>)]) -> PathBuf {
    let path = dir.join("book.xlsb");
    let mut zip = ZipWriter::new(File::create(&path).unwrap());
    for (name, body) in parts {
        zip.start_file(*name, SimpleFileOptions::default()).unwrap();
        zip.write_all(body).unwrap();
    }
    zip.finish().unwrap();
    path
}

fn charged(sheet: Vec<u8>, table: &[&str], budget: u64) -> Result<(), String> {
    let dir = tempfile::tempdir().unwrap();
    let mut parts = vec![("xl/worksheets/sheet1.bin", sheet)];
    if !table.is_empty() {
        parts.push(("xl/sharedStrings.bin", table_of(table)));
    }
    match normalize_io(&package(dir.path(), &parts), budget) {
        Ok(_) => Ok(()),
        Err(Failure::Refused(error)) => {
            assert_eq!(error.kind(), "needs-memory");
            Err(error.to_string())
        }
        Err(_) => panic!("the workbook was not refused for memory"),
    }
}

const CONVERSION: u64 = 64 * 1024 * 1024;

pub(super) fn limit(size: u64) -> u64 {
    (size + CONVERSION).next_multiple_of(32)
}

fn inline_size(cells: u64, units: u64, bytes: u64) -> u64 {
    cells * text_cell_size(TextCell::Inline, units, bytes)
}

fn shared_size(cells: u64, units: u64, bytes: u64) -> u64 {
    cells * text_cell_size(TextCell::Shared, units, bytes)
        + text_cell_size(TextCell::Table, units, bytes)
}

#[test]
fn inline_text_is_charged_per_cell_for_its_units_and_bytes() {
    let size = inline_size(10, 1_000, 1_000);
    charged(text_sheet(10, &"x".repeat(1_000)), &[], limit(size)).unwrap();
    let message = charged(text_sheet(10, &"x".repeat(1_000)), &[], limit(size) - 32).unwrap_err();
    assert!(message.contains("sheet 'xl/worksheets/sheet1.bin' spans 10 cells"));
}

#[test]
fn inline_charge_grows_with_the_number_of_cells() {
    let text = "x".repeat(1_000);
    let budget = limit(inline_size(250, 1_000, 1_000));
    charged(text_sheet(250, &text), &[], budget).unwrap();
    charged(text_sheet(1_000, &text), &[], budget).unwrap_err();
    charged(
        text_sheet(1_000, &text),
        &[],
        limit(inline_size(1_000, 1_000, 1_000)),
    )
    .unwrap();
}

#[test]
fn inline_text_is_charged_in_utf8_bytes() {
    let size = limit(inline_size(10, 1_000, 2_000));
    charged(text_sheet(10, &"é".repeat(1_000)), &[], size).unwrap();
    charged(text_sheet(10, &"é".repeat(1_000)), &[], size - 32).unwrap_err();
    charged(text_sheet(10, &"x".repeat(1_000)), &[], size - 32).unwrap();
}

#[test]
fn a_reference_is_charged_for_the_string_it_names() {
    let item = "x".repeat(1_024);
    let size = limit(shared_size(10, 1_024, 1_024));
    charged(reference_sheet(10), &[&item], size).unwrap();
    charged(reference_sheet(10), &[&item], size - 32).unwrap_err();
}

#[test]
fn many_references_to_short_strings_are_charged_their_real_cost() {
    let size = limit(shared_size(100_000, 2, 2));
    charged(reference_sheet(100_000), &["ab"], size).unwrap();
    charged(reference_sheet(100_000), &["ab"], size - 32).unwrap_err();
}

#[test]
fn references_and_inline_text_in_one_sheet_add_up() {
    let mut cells = vec![record(CELL_ISST, &[0; 12]); 5];
    cells.extend(vec![
        record(
            CELL_ST,
            &[vec![0; 8], wide(&"y".repeat(500))].concat()
        );
        5
    ]);
    let sheet = sheet_of(cells.into_iter());
    let size = limit(shared_size(5, 400, 400) + inline_size(5, 500, 500));
    charged(sheet.clone(), &[&"x".repeat(400)], size).unwrap();
    charged(sheet, &[&"x".repeat(400)], size - 32).unwrap_err();
}

#[test]
fn a_part_that_does_not_open_as_a_sheet_is_charged_all_the_same() {
    let part = text_sheet(10, &"x".repeat(1_000));
    let size = limit(inline_size(10, 1_000, 1_000));
    let mut headless = vec![0x82, 0x01, 0x00];
    headless.extend_from_slice(&part[3..]);
    assert_ne!(headless[..2], part[..2]);
    charged(headless.clone(), &[], size).unwrap();
    charged(headless, &[], size - 32).unwrap_err();
}

#[test]
fn the_text_charge_is_reported_before_the_span_charge() {
    let text = [vec![0; 8], wide(&"x".repeat(1_000))].concat();
    let far = [vec![19, 0, 0, 0, 0, 0, 0, 0], wide(&"x".repeat(1_000))].concat();
    let mut sheet = BEGIN_SHEET.to_vec();
    sheet.push(0);
    sheet.extend(record(ROW, &0u32.to_le_bytes()));
    sheet.extend(record(CELL_ST, &text));
    sheet.extend(record(ROW, &1_000_000u32.to_le_bytes()));
    sheet.extend(record(CELL_ST, &far));
    sheet.extend(record(END_SHEET_DATA, &[]));
    let message = charged(sheet, &[], 1 << 20).unwrap_err();
    assert!(message.contains("spans 2 cells"), "{message}");
    assert!(message.contains("~64.1 MiB"), "{message}");
}

#[test]
fn the_charge_does_not_fall_as_the_layout_widens() {
    let text = "é".repeat(1_000);
    let budget = limit(inline_size(1_000, 1_000, 2_000));
    charged(grid_sheet(1_000, 1, &text), &[], budget).unwrap();
    charged(grid_sheet(10, 100, &text), &[], budget).unwrap_err();
}

#[test]
fn a_wide_sheet_is_charged_for_its_columns_on_top_of_its_cells() {
    let text = "é".repeat(1_000);
    let size = inline_size(1_000, 1_000, 2_000);
    let wide_size = size + text_width_size(size, 1_000, 100);
    charged(grid_sheet(10, 100, &text), &[], limit(wide_size)).unwrap();
    charged(grid_sheet(10, 100, &text), &[], limit(wide_size) - 32).unwrap_err();
}

#[test]
fn the_column_term_is_a_fraction_of_the_text_charge_that_grows_with_width() {
    assert_eq!(text_width_size(1_000_000, 1_000, 1), 0);
    assert_eq!(text_width_size(1_000_000, 1_000, 101), 75_000);
    assert_eq!(text_width_size(1_000_000, 1_000, 16_384), 750_000);
    assert_eq!(text_width_size(1_000_000, 4, 16_384), 750_000);
    assert_eq!(text_width_size(0, 0, 16_384), 0);
}

fn refused_as(name: &str, target: &str) -> bool {
    let dir = tempfile::tempdir().unwrap();
    let relationships =
        format!("<Relationships><Relationship Id=\"rId1\" Target=\"{target}\"/></Relationships>");
    let parts = [
        ("xl/_rels/workbook.bin.rels", relationships.into_bytes()),
        (name, text_sheet(10, &"x".repeat(1_000))),
    ];
    let size = limit(inline_size(10, 1_000, 1_000));
    let read = |budget| normalize_io(&package(dir.path(), &parts), budget);
    assert!(read(size).is_ok(), "{name}");
    matches!(read(size - 32), Err(Failure::Refused(_)))
}

#[test]
fn every_part_the_workbook_names_as_a_sheet_is_charged() {
    for (name, target) in [
        ("xl/worksheets/sheet1.bin", "worksheets/sheet1.bin"),
        ("xl/worksheets/sheet1.data", "worksheets/sheet1.data"),
        (
            "xl/worksheets/binaryIndex1.bin",
            "worksheets/binaryIndex1.bin",
        ),
        ("xl/worksheets/sheet1.bin/", "worksheets/sheet1.bin/"),
        ("xl\\worksheets\\sheet1.bin", "worksheets/sheet1.bin"),
        ("xl/worksheets/s&t.data", "worksheets/s&amp;t.data"),
        ("xl/macrosheets/sheet1.bin", "macrosheets/sheet1.bin"),
        ("xl/chartsheets/sheet1.bin", "chartsheets/sheet1.bin"),
    ] {
        assert!(refused_as(name, target), "{name}");
    }
    assert!(!refused_as(
        "xl/worksheets/binaryIndex1.bin",
        "worksheets/sheet1.bin"
    ));
}
