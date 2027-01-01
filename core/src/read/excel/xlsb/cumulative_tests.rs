use super::charge_tests::{self, limit, record, sheet, text_sheet};
use super::{normalize_io, Failure};
use crate::read::dimensions::{
    text_cell_size, TextCell, LEGACY_BYTES_PER_CELL as SPAN_BYTES_PER_CELL,
};
use std::path::PathBuf;

const CELL_REAL: u16 = 0x05;

fn number_sheet(rows: u32, columns: u32) -> Vec<u8> {
    sheet(rows, columns, |column| {
        record(
            CELL_REAL,
            &[column.to_le_bytes().to_vec(), vec![0; 4], vec![0; 8]].concat(),
        )
    })
}

pub(super) fn package(dir: &std::path::Path, sheets: &[Vec<u8>]) -> PathBuf {
    let names: Vec<String> = (1..=sheets.len())
        .map(|sheet| format!("xl/worksheets/sheet{sheet}.bin"))
        .collect();
    let parts: Vec<(&str, Vec<u8>)> = names
        .iter()
        .zip(sheets)
        .map(|(name, body)| (name.as_str(), body.clone()))
        .collect();
    charge_tests::package(dir, &parts)
}

pub(super) fn refused(sheets: &[Vec<u8>], budget: u64) -> bool {
    let dir = tempfile::tempdir().unwrap();
    match normalize_io(&package(dir.path(), sheets), budget) {
        Ok(_) => false,
        Err(Failure::Refused(error)) => {
            assert_eq!(error.kind(), "needs-memory");
            true
        }
        Err(_) => panic!("the workbook was not refused for memory"),
    }
}

#[test]
fn the_text_of_every_sheet_counts_against_one_budget() {
    let text = "x".repeat(1_000);
    let one = 10 * text_cell_size(TextCell::Inline, 1_000, 1_000);
    let two = 2 * one;
    let sheets = [text_sheet(10, &text), text_sheet(10, &text)];
    assert!(!refused(&sheets[..1], limit(one)));
    assert!(refused(&sheets, limit(one)));
    assert!(!refused(&sheets, limit(two)));
    assert!(refused(&sheets, limit(two) - 32));
}

#[test]
fn the_span_of_every_sheet_counts_against_one_budget() {
    let sheets = [number_sheet(10, 10), number_sheet(10, 10)];
    let one = 100 * SPAN_BYTES_PER_CELL;
    assert!(!refused(&sheets[..1], one));
    assert!(refused(&sheets, one));
    assert!(!refused(&sheets, 2 * one));
    assert!(refused(&sheets, 2 * one - 32));
}
