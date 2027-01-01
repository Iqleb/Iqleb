use super::xls_formula_string_continue::{label, read, record, write_workbook, Sheet};
use crate::common::csv_text::csv_text;
use crate::xls_short_records::{string_record, BIFF8};
use iqleb_core::SheetSelector;
use std::path::Path;

pub(crate) fn formula_at(
    kind: u16,
    row: u16,
    xf: u16,
    value: f64,
    declared: u16,
    rgce: &[u8],
) -> Vec<u8> {
    let mut body = row.to_le_bytes().to_vec();
    body.extend([0, 0]);
    body.extend(xf.to_le_bytes());
    body.extend(value.to_le_bytes());
    body.extend([0; 6]);
    body.extend(declared.to_le_bytes());
    body.extend(rgce);
    record(kind, &body)
}

fn formula(kind: u16, row: u16, value: f64, declared: u16, rgce: &[u8]) -> Vec<u8> {
    formula_at(kind, row, 0, value, declared, rgce)
}

fn integer(value: u16) -> Vec<u8> {
    let mut out = vec![0x1E];
    out.extend(value.to_le_bytes());
    out
}

fn dimensions(length: usize) -> Vec<u8> {
    let mut body = 0u32.to_le_bytes().to_vec();
    body.extend(60u32.to_le_bytes());
    body.extend([0, 0, 2, 0]);
    body.resize(length, 0);
    record(0x0200, &body)
}

fn sheet(body: Vec<Vec<u8>>) -> Sheet {
    let mut cells = vec![label(0, 0, "f"), label(0, 1, "tag")];
    cells.extend(body);
    Sheet {
        name: "Data",
        visibility: 0,
        cells,
    }
}

pub(super) fn rows_of(path: &Path) -> Vec<String> {
    csv_text(path)
        .unwrap()
        .lines()
        .skip(1)
        .map(String::from)
        .collect()
}

fn with_version(path: &Path, version: u16) {
    let mut bytes = std::fs::read(path).unwrap();
    let mut found = 0;
    for at in 0..bytes.len() - 6 {
        if bytes[at..at + 4] == [0x09, 0x08, 0x10, 0x00] && bytes[at + 4..at + 6] == [0x00, 0x06] {
            bytes[at + 4..at + 6].copy_from_slice(&version.to_le_bytes());
            found += 1;
        }
    }
    assert_eq!(found, 2);
    std::fs::write(path, bytes).unwrap();
}

fn refusal(cells: Vec<Vec<u8>>) -> String {
    let dir = tempfile::tempdir().unwrap();
    let path = write_workbook(dir.path(), &[sheet(cells)]);
    csv_text(&path).unwrap_err().to_string()
}

fn rows(cells: Vec<Vec<u8>>) -> Vec<(String, String)> {
    let dir = tempfile::tempdir().unwrap();
    read(
        &write_workbook(dir.path(), &[sheet(cells)]),
        SheetSelector::Index(0),
    )
}

fn tagged(row: u16) -> Vec<u8> {
    label(row, 1, &format!("tag{}", row - 1))
}

#[test]
fn formula_records_with_every_alternate_id_keep_their_cached_numbers() {
    let cells = [0x0006, 0x0206, 0x0406]
        .into_iter()
        .zip(1u16..)
        .flat_map(|(kind, row)| {
            [
                formula(kind, row, f64::from(row), 3, &integer(row)),
                tagged(row),
            ]
        })
        .collect();
    let want = [("1", "tag0"), ("2", "tag1"), ("3", "tag2")];
    let got = rows(cells);
    let got: Vec<(&str, &str)> = got.iter().map(|(a, b)| (&a[..], &b[..])).collect();
    assert_eq!(got, want);
}

#[test]
fn an_alternate_id_formula_keeps_the_string_result_that_follows_it() {
    let cells = vec![
        formula(
            0x0406,
            1,
            f64::from_bits(0xFFFF_0000_0000_0000),
            3,
            &integer(1),
        ),
        string_record(BIFF8, "abc"),
        tagged(1),
    ];
    assert_eq!(rows(cells), [("abc".to_string(), "tag0".to_string())]);
}

#[test]
fn a_sixteen_byte_dimensions_record_converts_like_the_fourteen_byte_one() {
    let cells = vec![
        dimensions(16),
        formula(0x0006, 1, 7.0, 3, &integer(7)),
        tagged(1),
    ];
    assert_eq!(rows(cells), [("7".to_string(), "tag0".to_string())]);
}

#[test]
fn a_dimensions_record_cut_short_is_refused_by_name() {
    for length in [12, 13] {
        let message = refusal(vec![dimensions(length)]);
        assert!(message.contains("invalid-data"), "{length}: {message}");
        assert!(message.contains("DIMENSIONS"), "{length}: {message}");
        assert!(message.contains("offset"), "{length}: {message}");
        assert!(!message.contains("Xls error"), "{length}: {message}");
    }
}

#[test]
fn an_alternate_id_formula_that_is_not_a_formula_cell_is_refused_with_its_id_and_offset() {
    let mut cut = formula(0x0406, 1, 1.0, 0, &[]);
    cut.truncate(4 + 15);
    cut[2] = 15;
    let overrun = formula(0x0206, 1, 1.0, 9, &integer(1));
    let by_one = formula(0x0406, 1, 1.0, 4, &integer(1));
    for (cells, id) in [
        (vec![cut], "0x0406"),
        (vec![overrun], "0x0206"),
        (vec![by_one], "0x0406"),
    ] {
        let message = refusal(cells);
        assert!(message.contains("invalid-data"), "{id}: {message}");
        assert!(message.contains(id), "{id}: {message}");
        assert!(message.contains("offset"), "{id}: {message}");
    }
}

#[test]
fn an_excel_5_workbook_reads_its_alternate_id_formula_cells() {
    let dir = tempfile::tempdir().unwrap();
    let cells = vec![dimensions(10), formula(0x0406, 1, 2.5, 3, &integer(1))];
    let path = write_workbook(dir.path(), &[sheet(cells)]);
    with_version(&path, 0x0500);
    let rows = rows_of(&path);
    assert!(rows.iter().any(|row| row.starts_with("2.5")), "{rows:?}");
}

#[test]
fn a_workbook_that_is_neither_excel_5_nor_97_leaves_an_alternate_id_formula_to_calamine() {
    let dir = tempfile::tempdir().unwrap();
    let cells = vec![formula(0x0406, 1, 2.5, 9, &integer(1)), tagged(1)];
    let path = write_workbook(dir.path(), &[sheet(cells)]);
    with_version(&path, 0x0400);
    let message = csv_text(&path)
        .err()
        .map(|error| error.to_string())
        .unwrap_or_default();
    assert!(!message.contains("invalid-data"), "{message}");
}

#[test]
fn a_plain_formula_record_that_declares_more_than_it_holds_is_converted() {
    let cells = vec![formula(0x0006, 1, 2.5, 9, &integer(1)), tagged(1)];
    assert_eq!(rows(cells), [("2.5".to_string(), "tag0".to_string())]);
}
