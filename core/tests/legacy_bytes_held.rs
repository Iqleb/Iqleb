mod common;
#[path = "common/peak_alloc.rs"]
mod peak_alloc;

use std::path::{Path, PathBuf};

use common::xls_book::{sst_table, write_xls_sheets, write_xls_sheets_with};
use common::xls_grid::{cell_record, number, text, xls_records, Cell, COLUMNS};
use common::xlsb_book::{write_xlsb_numbers, write_xlsb_text};
use peak_alloc::{peak_of, ReallocTrackingAllocator};

#[global_allocator]
static ALLOCATOR: ReallocTrackingAllocator = ReallocTrackingAllocator;

const MIB: usize = 1 << 20;
const READER_MIB: usize = 128;

fn formula(row: u16, column: u16) -> Vec<u8> {
    let tail = [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 0, 0x1E, 1, 0];
    cell_record(0x0006, row, column, &tail)
}

fn distinct(row: u16, column: u16) -> Vec<u8> {
    let index = u32::from(row) * u32::from(COLUMNS) + u32::from(column);
    cell_record(0x00FD, row, column, &index.to_le_bytes())
}

fn xls(dir: &Path, rows: u32, cell: Cell) -> PathBuf {
    write_xls_sheets(dir, "book.xls", &[("S", xls_records(rows, cell))])
}

fn xls_distinct_strings(dir: &Path, rows: u32, cell: Cell) -> PathBuf {
    let strings: Vec<String> = (0..rows * u32::from(COLUMNS))
        .map(|index| format!("s{index:07}"))
        .collect();
    let table = sst_table(&strings);
    write_xls_sheets_with(dir, "book.xls", &table, &[("S", xls_records(rows, cell))])
}

fn xlsb(dir: &Path, rows: u32, _cell: Cell) -> PathBuf {
    write_xlsb_numbers(dir, "book.xlsb", rows, u32::from(COLUMNS))
}

const LONG_CELL: usize = 32_000;

fn xlsb_inline_narrow(dir: &Path, rows: u32, _cell: Cell) -> PathBuf {
    write_xlsb_text(dir, "book.xlsb", rows, 1, LONG_CELL, false)
}

fn xlsb_shared_narrow(dir: &Path, rows: u32, _cell: Cell) -> PathBuf {
    write_xlsb_text(dir, "book.xlsb", rows, 1, LONG_CELL, true)
}

fn xlsb_inline_wide(dir: &Path, rows: u32, _cell: Cell) -> PathBuf {
    write_xlsb_text(dir, "book.xlsb", rows, 32, 4_000, false)
}

fn xlsb_shared_wide(dir: &Path, rows: u32, _cell: Cell) -> PathBuf {
    write_xlsb_text(dir, "book.xlsb", rows, 32, 4_000, true)
}

fn charged_mib(message: &str) -> Option<f64> {
    let rest = message.split("(~").nth(1)?;
    let (number, rest) = rest.split_once(' ')?;
    let unit = rest.split_once(')')?.0;
    let scale = match unit {
        "KiB" => 1.0 / 1024.0,
        "MiB" => 1.0,
        "GiB" => 1024.0,
        _ => return None,
    };
    Some(number.parse::<f64>().ok()? * scale)
}

fn admitting_budget(label: &str, input: &Path, output: &Path) -> (usize, usize) {
    let options = iqleb_core::ConvertOptions {
        to: iqleb_core::OutputFormat::Csv,
        ..Default::default()
    };
    let mut budget = READER_MIB;
    loop {
        std::env::set_var("IQLEB_MEMORY_BUDGET_MB", budget.to_string());
        let (result, peak) = peak_of(|| iqleb_core::convert(input, output, &options, |_| {}));
        match result {
            Ok(_) => return (budget * MIB, peak),
            Err(error) if error.kind() == "needs-memory" => {
                let needed = charged_mib(&error.to_string()).expect("a charged size");
                budget = (needed.ceil() as usize).max(budget + 1);
            }
            Err(error) => panic!("{label}: {error}"),
        }
    }
}

type Build = fn(&Path, u32, Cell) -> PathBuf;

#[test]
fn a_sheet_admitted_under_a_budget_holds_no_more_than_that_budget() {
    let shapes: [(&str, Build, Cell, &[u32]); 9] = [
        ("xls numbers", xls, number, &[5_500, 22_000]),
        ("xls formulas", xls, formula, &[3_000, 12_000]),
        ("xls text", xls, text, &[3_000, 12_000]),
        (
            "xls distinct strings",
            xls_distinct_strings,
            distinct,
            &[3_000, 12_000],
        ),
        ("xlsb numbers", xlsb, number, &[7_100]),
        (
            "xlsb inline text narrow",
            xlsb_inline_narrow,
            text,
            &[400, 1_600],
        ),
        (
            "xlsb shared text narrow",
            xlsb_shared_narrow,
            text,
            &[600, 2_400],
        ),
        ("xlsb inline text wide", xlsb_inline_wide, text, &[150, 450]),
        (
            "xlsb shared text wide",
            xlsb_shared_wide,
            text,
            &[300, 1_200],
        ),
    ];
    for (name, build, cell, sizes) in shapes {
        for &rows in sizes {
            let dir = tempfile::tempdir().unwrap();
            let input = build(dir.path(), rows, cell);
            let output = dir.path().join("book.csv");
            let label = format!("{name} {rows} rows");
            let (budget, peak) = admitting_budget(&label, &input, &output);
            assert!(
                budget > READER_MIB * MIB,
                "{label}: the sheet is too small to be charged above the reader reservation"
            );
            assert!(
                peak <= budget,
                "{label}: peak {peak} bytes above the admitting budget {budget} bytes"
            );
        }
    }
}
