use crate::common::csv_text::csv_text as to_csv;
use std::path::{Path, PathBuf};

use iqleb_core::inspect;

use crate::avro_declared_counts::in_child_with_budget;
use crate::xlsb_short_records::{full, record, row, wide, workbook_parts, write_parts};

const BUDGET_MIB: u64 = 128;
const CELL_CHARACTERS: usize = 32_000;
const INLINE_CELLS: u32 = 275;
const SHARED_CELLS: u32 = 375;

fn write_inline(dir: &Path, cells: u32) -> PathBuf {
    let text = wide(&"b".repeat(CELL_CHARACTERS));
    let mut data = vec![row(0), record(0x06, &full(0, 0, &wide("h")))];
    for index in 1..=cells {
        data.push(row(index));
        data.push(record(0x06, &full(0, 0, &text)));
    }
    write_parts(dir, &format!("inline{cells}.xlsb"), workbook_parts(&data))
}

fn write_shared(dir: &Path, cells: u32) -> PathBuf {
    let mut item = vec![0u8];
    item.extend(wide(&"b".repeat(CELL_CHARACTERS)));
    let mut strings = record(0x9F, &[1, 0, 0, 0, 1, 0, 0, 0]);
    strings.extend(record(0x13, &item));
    let mut data = vec![row(0), record(0x06, &full(0, 0, &wide("h")))];
    for index in 1..=cells {
        data.push(row(index));
        data.push(record(0x07, &full(0, 0, &0u32.to_le_bytes())));
    }
    let mut parts = workbook_parts(&data);
    parts
        .iter_mut()
        .find(|(entry, _)| *entry == "xl/sharedStrings.bin")
        .unwrap()
        .1 = strings;
    write_parts(dir, &format!("shared{cells}.xlsb"), parts)
}

fn assert_refused(book: &Path) {
    let error = to_csv(book).unwrap_err();
    assert_eq!(error.kind(), "needs-memory", "{error}");
    let message = error.to_string();
    assert!(message.contains("safety limit"), "{message}");
    assert!(message.contains("128.0 MiB"), "{message}");
    let error = inspect(book, None).unwrap_err();
    assert_eq!(error.kind(), "needs-memory", "{error}");
    assert_eq!(error.to_string(), message);
}

fn assert_converts(book: &Path, cells: u32) {
    assert_eq!(to_csv(book).unwrap().lines().count(), cells as usize + 1);
    assert_eq!(
        inspect(book, None).unwrap().row_count,
        Some(u64::from(cells))
    );
}

#[test]
fn long_inline_text_cells_are_charged_before_the_grid_is_built() {
    if !in_child_with_budget(BUDGET_MIB) {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    assert_converts(&write_inline(dir.path(), INLINE_CELLS), INLINE_CELLS);
    assert_refused(&write_inline(dir.path(), INLINE_CELLS * 4));
}

#[test]
fn cells_naming_one_long_shared_string_are_charged_before_the_grid_is_built() {
    if !in_child_with_budget(BUDGET_MIB) {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    assert_converts(&write_shared(dir.path(), SHARED_CELLS), SHARED_CELLS);
    assert_refused(&write_shared(dir.path(), SHARED_CELLS * 4));
}
