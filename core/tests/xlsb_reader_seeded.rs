pub(crate) use crate::common::csv_text::csv_text as to_csv;
use std::path::{Path, PathBuf};

use iqleb_core::inspect;

use crate::avro_declared_counts::in_child_with_budget;
use crate::xlsb_short_records::{full, record, row, wide, workbook_parts, write_parts};

const BUDGET_MIB: u64 = 128;
const FORMULA_NUMBER: u16 = 0x09;
const FORMULA_BYTES: usize = 20_000;
const FORMULAS: u32 = 250;
const SPAN_ROWS: u32 = 700;
const SPAN_COLUMNS: u32 = 1_000;

pub(crate) struct Seeded(pub(crate) u64);

impl Seeded {
    fn next(&mut self) -> u8 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 24) as u8
    }

    pub(crate) fn bytes(&mut self, count: usize) -> Vec<u8> {
        (0..count).map(|_| self.next()).collect()
    }
}

fn formula_cell(seed: &mut Seeded) -> Vec<u8> {
    let mut value = vec![0u8; 8];
    value.extend([0, 0]);
    value.extend((FORMULA_BYTES as u32).to_le_bytes());
    value.extend(seed.bytes(FORMULA_BYTES));
    record(FORMULA_NUMBER, &full(0, 0, &value))
}

fn formula_book(dir: &Path, seed: u64, formulas: u32) -> PathBuf {
    let mut seed = Seeded(seed);
    let mut data = vec![row(0), record(0x06, &full(0, 0, &wide("h")))];
    for index in 1..=formulas {
        data.push(row(index));
        data.push(formula_cell(&mut seed));
    }
    write_parts(
        dir,
        &format!("formulas{formulas}.xlsb"),
        workbook_parts(&data),
    )
}

fn sparse_part() -> Vec<u8> {
    let mut sheet = record(0x81, &[]);
    let dimension: Vec<u8> = [0, SPAN_ROWS - 1, 0, SPAN_COLUMNS - 1]
        .iter()
        .flat_map(|value: &u32| value.to_le_bytes())
        .collect();
    sheet.extend(record(0x94, &dimension));
    sheet.extend(record(0x91, &[]));
    for (index, column) in [(0, 0), (SPAN_ROWS - 1, SPAN_COLUMNS - 1)] {
        sheet.extend(row(index));
        sheet.extend(record(0x05, &full(column, 0, &[0u8; 8])));
    }
    sheet.extend(record(0x92, &[]));
    sheet
}

fn sparse_book(dir: &Path, parts: usize) -> PathBuf {
    let mut entries = workbook_parts(&[row(0), record(0x06, &full(0, 0, &wide("h")))]);
    entries.retain(|(name, _)| *name != "xl/worksheets/sheet1.bin");
    for index in 1..=parts {
        let name: &'static str =
            Box::leak(format!("xl/worksheets/sheet{index}.bin").into_boxed_str());
        entries.push((name, sparse_part()));
    }
    write_parts(dir, &format!("sparse{parts}.xlsb"), entries)
}

pub(crate) fn assert_refused(book: &Path) {
    let error = to_csv(book).unwrap_err();
    assert_eq!(error.kind(), "needs-memory", "{error}");
    let message = error.to_string();
    assert!(message.contains("safety limit"), "{message}");
    let error = inspect(book, None).unwrap_err();
    assert_eq!(error.kind(), "needs-memory", "{error}");
    assert_eq!(error.to_string(), message);
}

#[test]
fn seeded_formula_family_is_charged_at_n_and_refused_at_eight_n() {
    if !in_child_with_budget(BUDGET_MIB) {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    assert!(to_csv(&formula_book(dir.path(), 7, FORMULAS)).is_ok());
    assert_refused(&formula_book(dir.path(), 7, FORMULAS * 8));
}

#[test]
fn seeded_part_family_is_charged_at_n_and_refused_at_eight_n() {
    if !in_child_with_budget(BUDGET_MIB) {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    assert!(to_csv(&sparse_book(dir.path(), 1)).is_ok());
    assert_refused(&sparse_book(dir.path(), 8));
}
