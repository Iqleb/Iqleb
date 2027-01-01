use crate::common::csv_text::csv_text;
use std::path::Path;

use iqleb_core::{convert, ConvertOptions, OutputFormat, SheetSelector};

use crate::xlsb_short_records::{
    full, record, row, short, wide, workbook_parts, write_parts, write_sheet,
};

const UNDECODABLE: &str = "invalid-data";
const ROW_HEADER: u16 = 0x00;
const WS_DIM: u16 = 0x94;
const BEGIN_SHEET: u16 = 0x81;
const FMLA_STRING: u16 = 0x08;
const CELL_ST: u16 = 0x06;
const SHORT_ST: u16 = 0x11;
const CELL_RSTRING: u16 = 0x3E;
const MINIMUM_BODIES: [(u16, usize); 11] = [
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
    sheet.extend(record(0x91, &[]));
    sheet.extend(cells.concat());
    sheet.extend(record(0x92, &[]));
    sheet
}

fn outcome(input: &Path) -> Result<(), String> {
    csv_text(input)
        .map(drop)
        .map_err(|error| error.kind().to_string())
}

fn assert_undecodable(dir: &Path, name: &str, sheet: Vec<u8>) {
    let input = write_sheet(dir, name, sheet);
    assert_eq!(outcome(&input), Err(UNDECODABLE.to_string()), "{name}");
}

#[test]
fn a_cell_record_one_byte_under_its_fixed_size_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    for (kind, minimum) in MINIMUM_BODIES {
        let cells = [row(0), record(kind, &vec![0; minimum - 1])];
        assert_undecodable(dir.path(), "under.xlsb", sheet_of(&cells));
    }
}

#[test]
fn a_cell_record_of_its_fixed_size_is_accepted() {
    let dir = tempfile::tempdir().unwrap();
    for (kind, minimum) in MINIMUM_BODIES {
        let cells = [row(0), record(kind, &vec![0; minimum])];
        let input = write_sheet(dir.path(), "exact.xlsb", sheet_of(&cells));
        assert_ne!(
            outcome(&input),
            Err(UNDECODABLE.to_string()),
            "kind {kind:#x}"
        );
    }
}

#[test]
fn an_empty_cell_record_is_refused_before_and_after_the_begin_record() {
    let dir = tempfile::tempdir().unwrap();
    let cells = [row(0), record(0x05, &[])];
    let with_begin = sheet_of(&cells);
    assert_undecodable(dir.path(), "without_begin.xlsb", with_begin[3..].to_vec());
    assert_undecodable(dir.path(), "with_begin.xlsb", with_begin);
}

#[test]
fn a_part_without_a_begin_record_is_read_when_it_is_sound() {
    let dir = tempfile::tempdir().unwrap();
    let sound = sheet_of(&[row(0), record(CELL_ST, &full(0, 0, &wide("a")))]);
    let input = write_sheet(dir.path(), "sound.xlsb", sound[3..].to_vec());
    assert_ne!(outcome(&input), Err(UNDECODABLE.to_string()));
}

#[test]
fn a_text_that_runs_past_its_cell_record_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let long = 3u32.to_le_bytes();
    let cells = [
        record(CELL_ST, &full(0, 0, &[&long[..], &[0; 4]].concat())),
        record(FMLA_STRING, &full(0, 0, &[&long[..], &[0; 4]].concat())),
        record(SHORT_ST, &short(0, &[&long[..], &[0; 4]].concat())),
        record(
            CELL_RSTRING,
            &full(0, 0, &[&[0u8][..], &long, &[0; 4]].concat()),
        ),
    ];
    for cell in cells {
        assert_undecodable(dir.path(), "text.xlsb", sheet_of(&[row(0), cell]));
    }
}

#[test]
fn a_text_that_fills_its_cell_record_exactly_is_accepted() {
    let dir = tempfile::tempdir().unwrap();
    let cells = [
        row(0),
        record(CELL_ST, &full(0, 0, &wide("ab"))),
        record(FMLA_STRING, &full(1, 0, &wide("ab"))),
        record(SHORT_ST, &short(0, &wide("ab"))),
        record(
            CELL_RSTRING,
            &full(3, 0, &[&[0u8][..], &wide("ab")].concat()),
        ),
    ];
    let input = write_sheet(dir.path(), "text.xlsb", sheet_of(&cells));
    assert_ne!(outcome(&input), Err(UNDECODABLE.to_string()));
}

#[test]
fn a_row_or_dimension_record_under_its_fixed_size_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let short_row = sheet_of(&[record(ROW_HEADER, &[0; 3])]);
    assert_undecodable(dir.path(), "row.xlsb", short_row);
    let mut short_dimension = record(BEGIN_SHEET, &[]);
    short_dimension.extend(record(WS_DIM, &[0; 15]));
    short_dimension.extend(record(0x91, &[]));
    short_dimension.extend(record(0x92, &[]));
    assert_undecodable(dir.path(), "dimension.xlsb", short_dimension);
}

#[test]
fn a_record_that_runs_past_the_end_of_the_part_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let mut sheet = record(BEGIN_SHEET, &[]);
    sheet.extend([0x7F, 0x80, 0x80, 0x01]);
    sheet.extend([0; 8]);
    assert_undecodable(dir.path(), "overrun.xlsb", sheet);
}

#[test]
fn a_part_named_like_an_index_in_the_worksheets_folder_is_not_scanned() {
    let dir = tempfile::tempdir().unwrap();
    let mut parts = workbook_parts(&[row(0), record(CELL_ST, &full(0, 0, &wide("a")))]);
    let beyond_the_last_column = [row(0), record(0x05, &full(20_000, 0, &[0; 8]))].concat();
    parts.push(("xl/worksheets/binaryIndex1.bin", beyond_the_last_column));
    let input = write_parts(dir.path(), "index.xlsb", parts);
    assert_eq!(outcome(&input), Ok(()));
}

#[test]
fn a_damaged_worksheet_part_fails_its_own_sheet_and_leaves_the_others_converting() {
    let dir = tempfile::tempdir().unwrap();
    let book = dir.path().join("book.xlsb");
    std::fs::copy(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/xlsb/one_damaged_sheet.xlsb"),
        &book,
    )
    .unwrap();
    let read = |name: &str| {
        let output = dir.path().join(format!("{name}.csv"));
        let options = ConvertOptions {
            to: OutputFormat::Csv,
            sheet: Some(SheetSelector::Name(name.to_string())),
            ..Default::default()
        };
        convert(&book, &output, &options, |_| {}).map(|report| report.rows)
    };
    assert_eq!(read("Data").unwrap(), 3);
    assert_eq!(read("Data2").unwrap_err().kind(), UNDECODABLE);
    assert_eq!(read("Data3").unwrap(), 3);
}
