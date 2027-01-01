use crate::common;
use crate::xls_formula_string_continue::{bof, container, record as xls_record};
use crate::xls_label_byte_order_marks::wide_label;
use crate::xlsb_short_records::{full, record, row, wide, workbook_parts, write_parts};

use iqleb_core::{convert, sheet_names, ConvertOptions, OutputFormat, SheetSelector};
use std::path::{Path, PathBuf};

const CELL_ST: u16 = 0x06;
const BOM: char = '\u{feff}';
const SWAPPED: char = '\u{fffe}';

fn names() -> Vec<String> {
    vec![format!("{BOM}Sh"), format!("{SWAPPED}Sh"), "Plain".into()]
}

fn xls_sheet(cells: &[String]) -> Vec<u8> {
    let mut out = bof(0x10);
    let mut dimensions = 0u32.to_le_bytes().to_vec();
    dimensions.extend((cells.len() as u32).to_le_bytes());
    dimensions.extend([0, 0, 1, 0, 0, 0]);
    out.extend(xls_record(0x0200, &dimensions));
    for (row, cell) in cells.iter().enumerate() {
        out.extend(wide_label(row as u16, 0, cell));
    }
    out.extend(xls_record(0x000A, &[]));
    out
}

fn xls_book_of(dir: &Path, sheets: &[(String, Vec<u8>)], count_extra: u8) -> PathBuf {
    let bound = |position: usize, name: &str| {
        let units: Vec<u16> = name.encode_utf16().collect();
        let mut body = (position as u32).to_le_bytes().to_vec();
        body.extend([0, 0, units.len() as u8 + count_extra, 1]);
        body.extend(units.iter().flat_map(|unit| unit.to_le_bytes()));
        xls_record(0x0085, &body)
    };
    let globals = bof(5).len()
        + sheets
            .iter()
            .map(|(name, _)| bound(0, name).len())
            .sum::<usize>()
        + 4;
    let mut stream = bof(5);
    let mut at = globals;
    for (name, sheet) in sheets {
        stream.extend(bound(at, name));
        at += sheet.len();
    }
    stream.extend(xls_record(0x000A, &[]));
    for (_, sheet) in sheets {
        stream.extend(sheet);
    }
    stream.resize(stream.len().max(4096), 0);
    let path = dir.join("names.xls");
    std::fs::write(&path, container(&stream)).unwrap();
    path
}

fn xls_book(dir: &Path, names: &[String]) -> PathBuf {
    let sheet = xls_sheet(&["h".into(), format!("{BOM}a"), format!("{SWAPPED}b")]);
    let sheets: Vec<_> = names
        .iter()
        .map(|name| (name.clone(), sheet.clone()))
        .collect();
    xls_book_of(dir, &sheets, 0)
}

fn xlsb_book(dir: &Path, name: &str) -> PathBuf {
    xlsb_book_of(dir, &[name.to_string()])
}

fn xlsb_book_of(dir: &Path, names: &[String]) -> PathBuf {
    let cells = vec![
        row(0),
        record(CELL_ST, &full(0, 0, &wide("h"))),
        row(1),
        record(CELL_ST, &full(0, 0, &wide(&format!("{BOM}a")))),
    ];
    let mut parts = workbook_parts(&cells);
    let mut workbook = record(0x99, &[0, 0, 0, 0]);
    for (index, name) in names.iter().enumerate() {
        let mut bundle = 0u32.to_le_bytes().to_vec();
        bundle.extend((index as u32 + 1).to_le_bytes());
        bundle.extend(wide("rId1"));
        bundle.extend(wide(name));
        workbook.extend(record(0x9C, &bundle));
    }
    workbook.extend(record(0x90, &[]));
    workbook.extend(record(0x9D, &[0; 4]));
    parts[1].1 = workbook;
    write_parts(dir, "names.xlsb", parts)
}

fn csv_of(input: &Path, sheet: &str) -> String {
    let output = input.with_extension("csv");
    let options = ConvertOptions {
        to: OutputFormat::Csv,
        sheet: Some(SheetSelector::Name(sheet.into())),
        ..Default::default()
    };
    convert(input, &output, &options, |_| {}).unwrap();
    std::fs::read_to_string(output).unwrap()
}

#[test]
fn an_xls_sheet_name_keeps_a_leading_byte_order_mark() {
    let dir = tempfile::tempdir().unwrap();
    let book = xls_book(dir.path(), &names());
    assert_eq!(sheet_names(&book).unwrap(), names());
}

#[test]
fn marked_cells_of_an_xls_sheet_with_a_marked_name_are_kept() {
    let dir = tempfile::tempdir().unwrap();
    let book = xls_book(dir.path(), &names());
    for name in names() {
        assert_eq!(
            csv_of(&book, &name),
            format!("h\n{BOM}a\n{SWAPPED}b\n"),
            "{name:?}"
        );
    }
}

#[test]
fn marked_cells_of_the_default_xls_sheet_with_a_marked_name_are_kept() {
    let dir = tempfile::tempdir().unwrap();
    let book = xls_book(dir.path(), &[format!("{BOM}Sh")]);
    let csv = std::fs::read_to_string(common::convert_to(&book, OutputFormat::Csv)).unwrap();
    assert_eq!(csv, format!("h\n{BOM}a\n{SWAPPED}b\n"));
}

#[test]
fn an_xlsb_sheet_name_keeps_a_leading_byte_order_mark() {
    for name in [format!("{BOM}Sh"), format!("{SWAPPED}Sh"), format!("{BOM}")] {
        let dir = tempfile::tempdir().unwrap();
        let book = xlsb_book(dir.path(), &name);
        assert_eq!(sheet_names(&book).unwrap(), std::slice::from_ref(&name));
        assert_eq!(csv_of(&book, &name), format!("h\n{BOM}a\n"), "{name:?}");
    }
}

fn selected(input: &Path, sheet: SheetSelector) -> Result<String, String> {
    let output = input.with_extension("selected.csv");
    let options = ConvertOptions {
        to: OutputFormat::Csv,
        sheet: Some(sheet),
        ..Default::default()
    };
    convert(input, &output, &options, |_| {})
        .map(|_| std::fs::read_to_string(output).unwrap())
        .map_err(|error| error.to_string())
}

#[test]
fn an_xls_sheet_whose_name_collides_with_its_unmarked_twin_keeps_the_names_the_reader_gives() {
    for order in [
        [format!("{BOM}A"), "A".into()],
        ["A".into(), format!("{BOM}A")],
    ] {
        let dir = tempfile::tempdir().unwrap();
        let sheets: Vec<_> = order
            .iter()
            .enumerate()
            .map(|(index, name)| {
                (
                    name.clone(),
                    xls_sheet(&["h".into(), format!("cell{index}")]),
                )
            })
            .collect();
        let book = xls_book_of(dir.path(), &sheets, 0);
        assert_eq!(sheet_names(&book).unwrap(), order, "{order:?}");
        assert!(selected(&book, SheetSelector::Name(format!("{BOM}A"))).is_ok());
    }
}

#[test]
fn an_xlsb_sheet_whose_name_collides_with_its_unmarked_twin_keeps_the_names_the_reader_gives() {
    for order in [
        [format!("{BOM}A"), "A".into()],
        ["A".into(), format!("{BOM}A")],
    ] {
        let dir = tempfile::tempdir().unwrap();
        let book = xlsb_book_of(dir.path(), &order);
        assert_eq!(sheet_names(&book).unwrap(), order, "{order:?}");
        assert!(selected(&book, SheetSelector::Name(format!("{BOM}A"))).is_ok());
    }
}

#[test]
fn an_xls_sheet_name_longer_than_its_record_is_refused() {
    for extra in [1, 7] {
        let dir = tempfile::tempdir().unwrap();
        let sheets = [(format!("{BOM}A"), xls_sheet(&["h".into(), "x".into()]))];
        let book = xls_book_of(dir.path(), &sheets, extra);
        let listing = sheet_names(&book).unwrap_err().to_string();
        assert!(listing.contains("BOUNDSHEET record"), "{extra}: {listing}");
        let refusal = selected(&book, SheetSelector::Index(0)).unwrap_err();
        assert!(refusal.contains("BOUNDSHEET record"), "{extra}: {refusal}");
    }
}
