use std::path::PathBuf;

use super::book_tests::{assert_boundary, xls_book};
use super::check;
use crate::read::dimensions::{
    human_bytes, XLS_BYTES_PER_CELL as CELL, XLS_FORMULA_BYTES as FORMULA,
    XLS_STRING_BYTES as STRING, XLS_TABLE_ENTRY_BYTES as ENTRY, XLS_TEXT_COPIES as TEXT,
};

const ROWS: u16 = 50;
const COLUMNS: u16 = 50;
const CELLS: u64 = ROWS as u64 * COLUMNS as u64;
const NUMBER: u16 = 0x0203;
const LABEL: u16 = 0x0204;
const RSTRING: u16 = 0x00D6;
const FORMULA_RECORD: u16 = 0x0006;
const STRING_RECORD: u16 = 0x0207;

fn position(row: u16, column: u16) -> Vec<u8> {
    [row.to_le_bytes(), column.to_le_bytes(), [0, 0]].concat()
}

fn number(row: u16, column: u16) -> Vec<u8> {
    let body = [position(row, column), vec![0; 8]].concat();
    xls_book::xls_record(NUMBER, &body)
}

fn formula(row: u16, column: u16, expression: usize) -> Vec<u8> {
    let mut body = [position(row, column), vec![0; 8 + 2 + 4]].concat();
    body.extend((expression as u16).to_le_bytes());
    body.extend(vec![0; expression]);
    xls_book::xls_record(FORMULA_RECORD, &body)
}

fn text_body(characters: u16, flags: u8, bytes: &[u8]) -> Vec<u8> {
    [
        characters.to_le_bytes().to_vec(),
        vec![flags],
        bytes.to_vec(),
    ]
    .concat()
}

fn label(kind: u16, row: u16, column: u16, characters: u16, flags: u8, bytes: &[u8]) -> Vec<u8> {
    let body = [position(row, column), text_body(characters, flags, bytes)].concat();
    xls_book::xls_record(kind, &body)
}

fn ascii_label(row: u16, column: u16, text: &str) -> Vec<u8> {
    label(LABEL, row, column, text.len() as u16, 0, text.as_bytes())
}

fn grid(cell: impl Fn(u16, u16) -> Vec<u8>) -> Vec<u8> {
    let mut records = Vec::new();
    for row in 0..ROWS {
        for column in 0..COLUMNS {
            records.extend(cell(row, column));
        }
    }
    records
}

fn book(sheets: &[(&str, Vec<u8>)]) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let path = xls_book::write_xls_sheets(dir.path(), "book.xls", sheets);
    (dir, path)
}

#[test]
fn a_number_is_charged_one_cell() {
    let (_dir, path) = book(&[("a", grid(number))]);
    assert_boundary(&path, CELLS * CELL);
}

#[test]
fn a_formula_is_charged_a_formula_and_four_times_its_expression() {
    for expression in [0, 3, 40] {
        let (_dir, path) = book(&[("a", grid(|r, c| formula(r, c, expression)))]);
        assert_boundary(&path, CELLS * (CELL + FORMULA + TEXT * expression as u64));
    }
}

#[test]
fn an_inline_label_is_charged_a_string_and_four_times_its_utf8_bytes() {
    let ascii = |r, c| ascii_label(r, c, "abcde");
    let latin_one = |r, c| label(LABEL, r, c, 5, 0, &[0xE9; 5]);
    let wide = |r, c| {
        label(
            LABEL,
            r,
            c,
            5,
            1,
            &"中"
                .repeat(5)
                .encode_utf16()
                .flat_map(u16::to_le_bytes)
                .collect::<Vec<_>>(),
        )
    };
    for (cell, bytes) in [
        (&ascii as &dyn Fn(u16, u16) -> Vec<u8>, 5),
        (&latin_one, 10),
        (&wide, 15),
    ] {
        let (_dir, path) = book(&[("a", grid(cell))]);
        assert_boundary(&path, CELLS * (CELL + STRING + TEXT * bytes));
    }
}

#[test]
fn text_longer_than_one_read_is_charged_in_full() {
    let text = "x".repeat(700);
    let (_dir, path) = book(&[("a", grid(|r, c| ascii_label(r, c, &text)))]);
    assert_boundary(&path, CELLS * (CELL + STRING + TEXT * 700));
}

#[test]
fn a_rich_string_is_charged_like_a_label() {
    let (_dir, path) = book(&[("a", grid(|r, c| label(RSTRING, r, c, 4, 0, b"abcd")))]);
    assert_boundary(&path, CELLS * (CELL + STRING + TEXT * 4));
}

#[test]
fn the_string_result_of_a_formula_is_charged_a_string_and_its_text() {
    let cell = |r, c| {
        let body = text_body(6, 0, b"result");
        [formula(r, c, 3), xls_book::xls_record(STRING_RECORD, &body)].concat()
    };
    let (_dir, path) = book(&[("a", grid(cell))]);
    assert_boundary(
        &path,
        CELLS * (CELL + FORMULA + TEXT * 3 + STRING + TEXT * 6),
    );
}

#[test]
fn a_text_claiming_more_characters_than_the_record_holds_is_charged_what_it_holds() {
    let (_dir, path) = book(&[(
        "a",
        grid(|r, c| label(LABEL, r, c, 1_000, 0, b"abcdefghij")),
    )]);
    assert_boundary(&path, CELLS * (CELL + STRING + TEXT * 10));
}

#[test]
fn a_wide_text_cut_in_the_middle_of_a_character_is_charged_the_whole_characters_only() {
    let cell = |r, c| label(LABEL, r, c, 5, 1, &[b'a', 0, b'b', 0, b'c', 0, b'd']);
    let (_dir, path) = book(&[("a", grid(cell))]);
    assert_boundary(&path, CELLS * (CELL + STRING + TEXT * 3));
}

#[test]
fn a_label_too_short_to_hold_text_is_a_cell_and_not_a_string() {
    let short = |r, c| xls_book::xls_record(LABEL, &[position(r, c), vec![0, 0]].concat());
    let (_dir, path) = book(&[("a", grid(short))]);
    assert_boundary(&path, CELLS * CELL);
}

#[test]
fn sheets_add_up_beyond_two() {
    let sheets = [
        ("a", grid(number)),
        ("b", grid(|r, c| formula(r, c, 3))),
        ("c", grid(|r, c| ascii_label(r, c, "abc"))),
        ("d", grid(number)),
    ];
    let (_dir, path) = book(&sheets);
    let exact = CELLS * CELL
        + CELLS * (CELL + FORMULA + TEXT * 3)
        + CELLS * (CELL + STRING + TEXT * 3)
        + CELLS * CELL;
    assert_boundary(&path, exact);
}

#[test]
fn the_cells_and_the_text_of_a_sheet_are_refused_only_together() {
    let (_dir, path) = book(&[("a", grid(|r, c| ascii_label(r, c, &"x".repeat(100))))]);
    let cells = CELLS * (CELL + STRING);
    let text = CELLS * TEXT * 100;
    let budget = (cells + text).next_multiple_of(32) - 32;
    assert!(budget > cells.max(text));
    assert_eq!(check(&path, budget).unwrap_err().kind(), "needs-memory");
}

#[test]
fn the_refusal_names_the_cells_and_the_whole_charge_with_text_present() {
    let (_dir, path) = book(&[("a", grid(|r, c| ascii_label(r, c, &"x".repeat(100))))]);
    let exact = CELLS * (CELL + STRING + TEXT * 100);
    let message = check(&path, exact.next_multiple_of(32) - 32)
        .unwrap_err()
        .to_string();
    assert!(message.contains("sheet 'a' spans 2,500 cells"), "{message}");
    assert!(message.contains(&human_bytes(exact)), "{message}");
}

#[test]
fn a_sheet_that_repeats_a_name_is_charged_beside_the_last_one_with_that_name_only() {
    let sheets = [
        ("a", grid(number)),
        ("a", grid(|r, c| formula(r, c, 3))),
        ("a", grid(|r, c| ascii_label(r, c, "abc"))),
    ];
    let (_dir, path) = book(&sheets);
    let exact = CELLS * (CELL + FORMULA + TEXT * 3) + CELLS * (CELL + STRING + TEXT * 3);
    assert_boundary(&path, exact);
}

fn label_sst(row: u16, column: u16, index: u32) -> Vec<u8> {
    let body = [position(row, column), index.to_le_bytes().to_vec()].concat();
    xls_book::xls_record(0x00FD, &body)
}

fn book_with_strings(
    strings: &[String],
    sheets: &[(&str, Vec<u8>)],
) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let table = xls_book::sst_table(strings);
    let path = xls_book::write_xls_sheets_with(dir.path(), "book.xls", &table, sheets);
    (dir, path)
}

#[test]
fn every_distinct_string_of_the_table_is_charged_for_its_entry_and_its_bytes() {
    let strings: Vec<String> = (0..CELLS).map(|index| format!("s{index:07}")).collect();
    let cells = grid(|r, c| label_sst(r, c, u32::from(r) * u32::from(COLUMNS) + u32::from(c)));
    let (_dir, path) = book_with_strings(&strings, &[("a", cells)]);
    let exact = CELLS * (CELL + STRING + TEXT * 8) + CELLS * 8 + CELLS * ENTRY;
    assert_boundary(&path, exact);
}

#[test]
fn a_string_shared_by_every_cell_is_charged_one_entry() {
    let strings = vec!["abcdefgh".to_string()];
    let (_dir, path) = book_with_strings(&strings, &[("a", grid(|r, c| label_sst(r, c, 0)))]);
    let exact = CELLS * (CELL + STRING + TEXT * 8) + 8 + ENTRY;
    assert_boundary(&path, exact);
}
