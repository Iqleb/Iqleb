use crate::common::csv_text::csv_text;
use std::path::{Path, PathBuf};

use crate::xlsb_short_records::{
    self, full, record, row, short, workbook_part, workbook_parts, write_parts,
};

const BEGIN_SHEET: u16 = 0x81;
const WS_DIM: u16 = 0x94;
const BEGIN_SHEET_DATA: u16 = 0x91;
const END_SHEET_DATA: u16 = 0x92;
const END_SHEET: u16 = 0x82;
const CELL_REAL: u16 = 0x05;
const SHORT_REAL: u16 = 0x10;
const SENTENCE: &str = "the Excel reader could not decode this file";
const COLUMNS: u32 = 16384;
const FIXED_BODIES: [(u16, usize); 11] = [
    (0x01, 8),
    (0x02, 12),
    (0x03, 9),
    (0x04, 9),
    (0x05, 16),
    (0x06, 12),
    (0x07, 12),
    (0x08, 12),
    (0x09, 16),
    (0x0A, 9),
    (0x0B, 9),
];

fn sheet_of(cells: &[Vec<u8>]) -> Vec<u8> {
    let mut sheet = record(BEGIN_SHEET, &[]);
    sheet.extend(record(WS_DIM, &[0; 16]));
    sheet.extend(record(BEGIN_SHEET_DATA, &[]));
    sheet.extend(cells.concat());
    sheet.extend(record(END_SHEET_DATA, &[]));
    sheet.extend(record(END_SHEET, &[]));
    sheet
}

fn write_sheet(dir: &Path, name: &str, cells: &[Vec<u8>]) -> PathBuf {
    xlsb_short_records::write_sheet(dir, name, sheet_of(cells))
}

fn outcome(input: &Path) -> Result<String, String> {
    csv_text(input).map_err(|error| error.to_string())
}

fn real(column: u32, value: f64) -> Vec<u8> {
    record(CELL_REAL, &full(column, 0, &value.to_le_bytes()))
}

fn converts(cells: &[Vec<u8>]) -> String {
    let dir = tempfile::tempdir().unwrap();
    outcome(&write_sheet(dir.path(), "ok.xlsb", cells)).unwrap()
}

fn refusal(cells: &[Vec<u8>]) -> String {
    let dir = tempfile::tempdir().unwrap();
    outcome(&write_sheet(dir.path(), "dup.xlsb", cells)).unwrap_err()
}

#[test]
fn a_repeated_coordinate_in_one_row_is_refused_as_undecodable() {
    let message = refusal(&[row(0), real(0, 1.0), real(0, 2.0)]);
    assert!(message.contains(SENTENCE), "{message}");
}

#[test]
fn every_full_cell_kind_repeated_at_one_coordinate_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    for (kind, size) in FIXED_BODIES {
        let cell = record(kind, &full(0, 0, &vec![0; size - 8]));
        let single = outcome(&write_sheet(
            dir.path(),
            "one.xlsb",
            &[row(0), cell.clone()],
        ));
        assert!(
            !single.is_err_and(|message| message.contains(SENTENCE)),
            "kind {kind:#x}"
        );
        let message = outcome(&write_sheet(
            dir.path(),
            "two.xlsb",
            &[row(0), cell.clone(), cell],
        ))
        .unwrap_err();
        assert!(message.contains(SENTENCE), "kind {kind:#x}: {message}");
    }
}

#[test]
fn a_full_cell_repeating_the_column_of_a_short_cell_is_refused() {
    let message = refusal(&[
        row(0),
        record(SHORT_REAL, &short(0, &1f64.to_le_bytes())),
        real(0, 2.0),
    ]);
    assert!(message.contains(SENTENCE), "{message}");
}

#[test]
fn a_cell_in_every_column_of_a_row_converts_and_one_more_is_refused() {
    let mut cells = vec![row(0)];
    cells.extend((0..COLUMNS).map(|column| real(column, f64::from(column))));
    converts(&cells);
    cells.push(real(COLUMNS - 1, 1.0));
    assert!(refusal(&cells).contains(SENTENCE));
}

#[test]
fn the_same_column_in_different_rows_converts() {
    let csv = converts(&[
        row(0),
        real(0, 1.0),
        row(1),
        real(0, 2.0),
        row(2),
        real(0, 3.0),
    ]);
    assert_eq!(csv.trim(), "1\n2\n3");
}

#[test]
fn a_new_row_clears_every_column_of_the_previous_row() {
    let csv = converts(&[
        row(0),
        real(0, 1.0),
        real(100, 2.0),
        row(1),
        real(0, 3.0),
        real(100, 4.0),
    ]);
    assert!(csv.trim_end().ends_with(",4"), "{csv}");
}

#[test]
fn a_repeat_after_other_cells_of_the_same_row_is_refused() {
    assert!(refusal(&[row(0), real(0, 1.0), real(1, 2.0), real(0, 3.0)]).contains(SENTENCE));
}

#[test]
fn cells_in_columns_out_of_order_without_a_repeat_convert() {
    let csv = converts(&[row(0), real(2, 3.0), real(0, 1.0)]);
    assert_eq!(csv.trim(), "1,column_2,3");
}

#[test]
fn a_row_header_repeating_or_returning_to_an_earlier_row_keeps_the_cells_seen() {
    assert!(refusal(&[row(0), real(0, 1.0), row(0), real(0, 2.0)]).contains(SENTENCE));
    assert!(refusal(&[row(1), real(0, 1.0), row(0), row(1), real(0, 2.0)]).contains(SENTENCE));
    assert!(refusal(&[
        row(0),
        real(0, 1.0),
        row(1),
        real(0, 2.0),
        row(0),
        real(0, 3.0)
    ])
    .contains(SENTENCE));
    converts(&[row(1), real(0, 1.0), row(0), real(1, 2.0)]);
}

#[test]
fn rising_row_headers_do_not_hide_a_return_to_the_same_cells() {
    let cells: Vec<Vec<u8>> = (1..=3)
        .flat_map(|rising| [row(0), real(0, 1.0), real(1, 2.0), row(rising)])
        .collect();
    assert!(refusal(&cells).contains(SENTENCE));
}

#[test]
fn rows_in_ascending_order_with_the_same_columns_still_convert() {
    let cells: Vec<Vec<u8>> = (0..3)
        .flat_map(|index| [row(index), real(0, 1.0), real(1, 2.0)])
        .collect();
    converts(&cells);
}

#[test]
fn a_sheet_named_with_the_refusal_sentence_still_converts() {
    let dir = tempfile::tempdir().unwrap();
    let mut parts = workbook_parts(&[row(0), real(0, 1.0)]);
    parts[1].1 = workbook_part(SENTENCE);
    let input = write_parts(dir.path(), "named.xlsb", parts);
    assert_eq!(outcome(&input).unwrap().trim(), "1");
}

#[cfg(unix)]
mod under_a_memory_cap {
    use std::io::Write;
    use std::process::Command;

    use super::*;

    const CHILD_ENV: &str = "IQLEB_XLSB_REPEATED_CELLS_CHILD";
    const CAP_KIB: u64 = 700_000;
    const REPEATS: u64 = 3_000_000;
    const CHUNK: u64 = 100_000;
    const RISING_ROWS: u32 = 1_000_000;
    const RETURN_WIDTH: u32 = 16;
    const SAME_ROW: &str =
        "xlsb_repeated_cells::under_a_memory_cap::repeats_are_refused_before_memory_follows_their_count";
    const RETURNING: &str =
        "xlsb_repeated_cells::under_a_memory_cap::returning_rows_are_refused_before_memory_follows_their_count";

    #[test]
    fn repeats_are_refused_before_memory_follows_their_count() {
        if std::env::var(CHILD_ENV).is_ok() {
            child(same_row_stream);
            return;
        }
        run_capped(SAME_ROW);
    }

    #[test]
    fn returning_rows_are_refused_before_memory_follows_their_count() {
        if std::env::var(CHILD_ENV).is_ok() {
            child(returning_stream);
            return;
        }
        run_capped(RETURNING);
    }

    fn run_capped(test: &str) {
        let exe = std::env::current_exe().unwrap();
        let cap = if cfg!(target_os = "linux") {
            format!("ulimit -v {CAP_KIB} && ")
        } else {
            String::new()
        };
        let output = Command::new("sh")
            .arg("-c")
            .arg(format!("{cap}exec \"$0\" --exact {test} --nocapture"))
            .arg(exe)
            .env(CHILD_ENV, "1")
            .stdin(std::process::Stdio::null())
            .output()
            .unwrap();
        let log = format!(
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(output.status.success(), "{log}");
    }

    fn same_row_stream(writer: &mut dyn Write) {
        let chunk = real(0, 1.0).repeat(CHUNK as usize);
        writer.write_all(&row(0)).unwrap();
        for _ in 0..REPEATS / CHUNK {
            writer.write_all(&chunk).unwrap();
        }
    }

    fn returning_stream(writer: &mut dyn Write) {
        let cells = (0..RETURN_WIDTH)
            .flat_map(|column| real(column, f64::from(column)))
            .collect::<Vec<_>>();
        for rising in 1..=RISING_ROWS {
            writer.write_all(&row(0)).unwrap();
            writer.write_all(&cells).unwrap();
            writer.write_all(&row(rising)).unwrap();
        }
    }

    fn child(body: fn(&mut dyn Write)) {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("repeats.xlsb");
        let mut parts = workbook_parts(&[]);
        parts.retain(|(entry, _)| *entry != "xl/worksheets/sheet1.bin");
        let sheet = write_parts(dir.path(), "base.xlsb", parts);
        let head = [
            record(BEGIN_SHEET, &[]),
            record(WS_DIM, &[0; 16]),
            record(BEGIN_SHEET_DATA, &[]),
        ]
        .concat();
        let tail = [record(END_SHEET_DATA, &[]), record(END_SHEET, &[])].concat();
        let source = std::fs::File::open(&sheet).unwrap();
        let mut archive = zip::ZipArchive::new(source).unwrap();
        let mut writer = zip::ZipWriter::new(std::fs::File::create(&input).unwrap());
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Stored);
        for index in 0..archive.len() {
            let entry = archive.by_index(index).unwrap();
            writer.raw_copy_file(entry).unwrap();
        }
        writer
            .start_file("xl/worksheets/sheet1.bin", options)
            .unwrap();
        writer.write_all(&head).unwrap();
        body(&mut writer);
        writer.write_all(&tail).unwrap();
        writer.finish().unwrap();
        let message = outcome(&input).unwrap_err();
        assert!(message.contains(SENTENCE), "{message}");
    }
}
