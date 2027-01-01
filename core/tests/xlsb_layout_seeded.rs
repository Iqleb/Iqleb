use std::path::{Path, PathBuf};

use crate::avro_declared_counts::in_child_with_budget;
use crate::xlsb_reader_seeded::{assert_refused, to_csv, Seeded};
use crate::xlsb_short_records::{full, record, row, write_sheet as book};

const BUDGET_MIB: u64 = 128;
const ROWS: u32 = 700;
const COLUMNS: u32 = 1_000;
const BEGIN_SHEET: u16 = 0x81;
const DIMENSION: u16 = 0x94;
const BEGIN_VIEWS: u16 = 0x85;
const END_VIEWS: u16 = 0x86;
const BEGIN_DATA: u16 = 0x91;
const END_DATA: u16 = 0x92;
const FORMAT_INFO: u16 = 0x01E5;
const REAL: u16 = 0x05;
const ROW_PAST_THE_LAST: u32 = 0x0010_0001;
const UNDECODABLE: &str = "invalid-data";

#[derive(Clone, Copy, Debug)]
enum Layout {
    Plain,
    EndFirst,
    EndInViews,
    RowFirst,
    RowInViews,
    FarRowFirst,
}

const LAYOUTS: [Layout; 6] = [
    Layout::Plain,
    Layout::EndFirst,
    Layout::EndInViews,
    Layout::RowFirst,
    Layout::RowInViews,
    Layout::FarRowFirst,
];

fn views(inner: Vec<u8>) -> Vec<u8> {
    [record(BEGIN_VIEWS, &[]), inner, record(END_VIEWS, &[])].concat()
}

fn cell(seed: &mut Seeded, column: u32) -> Vec<u8> {
    let value = f64::from(seed.bytes(1)[0]) + 1.0;
    record(REAL, &full(column, 0, &value.to_le_bytes()))
}

fn part(layout: Layout, seed: u64, rows: u32) -> Vec<u8> {
    let mut seed = Seeded(seed);
    let dimension = record(DIMENSION, &[0; 16]);
    let last = rows - 1;
    let (lead, first_row) = match layout {
        Layout::Plain => (dimension, row(0)),
        Layout::EndFirst => ([record(END_DATA, &[]), dimension].concat(), row(0)),
        Layout::EndInViews => ([dimension, views(record(END_DATA, &[]))].concat(), row(0)),
        Layout::RowFirst => ([row(last), dimension].concat(), Vec::new()),
        Layout::RowInViews => ([dimension, views(row(last))].concat(), Vec::new()),
        Layout::FarRowFirst => ([row(ROW_PAST_THE_LAST), dimension].concat(), row(0)),
    };
    [
        record(BEGIN_SHEET, &[]),
        lead,
        record(BEGIN_DATA, &[]),
        first_row,
        cell(&mut seed, 0),
        row(last),
        cell(&mut seed, COLUMNS - 1),
        record(END_DATA, &[]),
        record(FORMAT_INFO, &[0; 12]),
    ]
    .concat()
}

fn layout_book(dir: &Path, layout: Layout, rows: u32) -> PathBuf {
    book(
        dir,
        &format!("{layout:?}{rows}.xlsb"),
        part(layout, 5, rows),
    )
}

#[test]
fn seeded_layout_family_reads_alike_at_n_and_is_refused_at_eight_n() {
    if !in_child_with_budget(BUDGET_MIB) {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let plain = to_csv(&layout_book(dir.path(), Layout::Plain, ROWS)).unwrap();
    assert_eq!(plain.lines().count(), ROWS as usize);
    for layout in LAYOUTS {
        let read = to_csv(&layout_book(dir.path(), layout, ROWS)).unwrap();
        assert_eq!(read, plain, "{layout:?}");
        assert_refused(&layout_book(dir.path(), layout, ROWS * 8));
    }
}

fn repeated_inside(seed: u64) -> Vec<u8> {
    let mut seed = Seeded(seed);
    [
        record(BEGIN_SHEET, &[]),
        record(DIMENSION, &[0; 16]),
        record(BEGIN_DATA, &[]),
        row(0),
        cell(&mut seed, 0),
        record(BEGIN_DATA, &[]),
        row(ROWS - 1),
        cell(&mut seed, COLUMNS - 1),
        record(END_DATA, &[]),
    ]
    .concat()
}

fn repeated_after(seed: u64) -> Vec<u8> {
    [
        part(Layout::Plain, seed, ROWS),
        record(BEGIN_DATA, &[]),
        record(END_DATA, &[]),
    ]
    .concat()
}

#[test]
fn seeded_layout_family_with_a_second_data_block_fails_the_sheet() {
    let dir = tempfile::tempdir().unwrap();
    for (name, sheet) in [
        ("inside.xlsb", repeated_inside(5)),
        ("after.xlsb", repeated_after(5)),
    ] {
        let error = to_csv(&book(dir.path(), name, sheet)).unwrap_err();
        assert_eq!(error.kind(), UNDECODABLE, "{name}: {error}");
    }
}

#[test]
fn seeded_layout_family_with_a_cut_trailing_record_reads_like_the_plain_form() {
    let dir = tempfile::tempdir().unwrap();
    let plain = part(Layout::Plain, 5, ROWS);
    let expected = to_csv(&book(dir.path(), "plain.xlsb", plain.clone())).unwrap();
    let mut cut = plain;
    cut.extend(&record(FORMAT_INFO, &[0; 12])[..5]);
    assert_eq!(
        to_csv(&book(dir.path(), "cut.xlsb", cut)).unwrap(),
        expected
    );
}

fn returning(seed: u64, lead: Vec<u8>) -> Vec<u8> {
    let mut seed = Seeded(seed);
    [
        record(BEGIN_SHEET, &[]),
        record(DIMENSION, &[0; 16]),
        lead,
        record(BEGIN_DATA, &[]),
        row(ROWS - 1),
        cell(&mut seed, COLUMNS - 1),
        row(0),
        cell(&mut seed, 0),
        record(END_DATA, &[]),
    ]
    .concat()
}

#[test]
fn seeded_layout_family_counts_rows_from_the_start_of_the_sheet_data() {
    let dir = tempfile::tempdir().unwrap();
    let lead = [row(0), cell(&mut Seeded(9), 1)].concat();
    let expected = to_csv(&book(dir.path(), "plain.xlsb", returning(5, Vec::new()))).unwrap();
    assert_eq!(
        to_csv(&book(dir.path(), "lead.xlsb", returning(5, lead))).unwrap(),
        expected
    );
}

fn headless(seed: u64, lead: Vec<u8>) -> Vec<u8> {
    [
        record(BEGIN_SHEET, &[]),
        record(DIMENSION, &[0; 16]),
        lead,
        record(BEGIN_DATA, &[]),
        cell(&mut Seeded(seed), 0),
        record(END_DATA, &[]),
    ]
    .concat()
}

#[test]
fn seeded_layout_family_counts_cells_from_the_start_of_the_sheet_data() {
    let dir = tempfile::tempdir().unwrap();
    let lead = [row(0), cell(&mut Seeded(9), 0)].concat();
    let expected = to_csv(&book(dir.path(), "plain.xlsb", headless(5, Vec::new()))).unwrap();
    assert_eq!(
        to_csv(&book(dir.path(), "lead.xlsb", headless(5, lead))).unwrap(),
        expected
    );
}
