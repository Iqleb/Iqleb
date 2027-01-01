use std::path::{Path, PathBuf};

use super::check;
use crate::read::dimensions::{
    XLS_BYTES_PER_CELL as CELL_COST, XLS_STRING_BYTES as STRING_COST,
    XLS_TABLE_ENTRY_BYTES as ENTRY_COST, XLS_TEXT_COPIES as TEXT_COPIES,
};

#[allow(dead_code)]
#[path = "../../../../../tests/common/xls_book.rs"]
pub(in crate::read::excel::xls) mod xls_book;

const CELLS: u32 = 300;
const LONG_CELLS: u64 = 44;
const HEADER_BYTES: u64 = 914;
const SPAN_CELLS: u64 = 2 * 256;
const ENTRIES: u64 = 257;

fn names(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| name.to_string()).collect()
}

fn book(tables: &[&str], sheets: &[&str]) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let path = xls_book::write_xls_book(dir.path(), "book.xls", tables, CELLS, &names(sheets));
    (dir, path)
}

fn charge(text_per_cell: u64, sheets: u64) -> u64 {
    let sheet = SPAN_CELLS * CELL_COST
        + u64::from(CELLS) * STRING_COST
        + TEXT_COPIES * (HEADER_BYTES + LONG_CELLS * text_per_cell);
    sheets * sheet + HEADER_BYTES + text_per_cell + ENTRIES * ENTRY_COST
}

pub(super) fn assert_boundary(path: &Path, exact: u64) {
    let budget = exact.next_multiple_of(32);
    check(path, budget).unwrap();
    let error = check(path, budget - 32).unwrap_err();
    assert_eq!(error.kind(), "needs-memory");
}

#[test]
fn the_charge_for_ascii_text_is_one_byte_per_character() {
    let text = "x".repeat(3_000);
    let (_dir, path) = book(&[&text], &["a"]);
    assert_boundary(&path, charge(3_000, 1));
}

#[test]
fn the_charge_for_latin_one_text_is_two_bytes_per_accented_character() {
    let text = "é".repeat(3_000);
    let (_dir, path) = book(&[&text], &["a"]);
    assert_boundary(&path, charge(6_000, 1));
}

#[test]
fn the_charge_for_cjk_text_is_three_bytes_per_character() {
    let text = "中".repeat(3_000);
    let (_dir, path) = book(&[&text], &["a"]);
    assert_boundary(&path, charge(9_000, 1));
}

#[test]
fn the_string_table_calamine_reads_is_the_last_one() {
    let big = "x".repeat(5_000);
    let small = "y".repeat(4_000);
    let (_dir, path) = book(&[&small, &big], &["a"]);
    assert_boundary(&path, charge(5_000, 1));
    let (_dir, path) = book(&[&big, &small], &["a"]);
    assert_boundary(&path, charge(4_000, 1));
}

#[test]
fn sheets_with_distinct_names_add_up() {
    let text = "x".repeat(3_000);
    let (_dir, path) = book(&[&text], &["a", "b"]);
    assert_boundary(&path, charge(3_000, 2));
}

#[test]
fn a_sheet_name_that_repeats_is_charged_beside_the_last_one_with_that_name_only() {
    let text = "x".repeat(3_000);
    let (_dir, path) = book(&[&text], &["a", "a", "a"]);
    assert_boundary(&path, charge(3_000, 2));
}
