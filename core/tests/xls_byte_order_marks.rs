use crate::common;
use crate::common::csv_text::{csv_text, sheet_csv};
use crate::xls_sst_surrogate::{assert_round_trip, plain, Entry};

use iqleb_core::SheetSelector;
use std::path::Path;

const BOM: char = '\u{feff}';
const SWAPPED: char = '\u{fffe}';

fn csv_of(name: &str) -> String {
    let input = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/xls")
        .join(name);
    let dir = tempfile::tempdir().unwrap();
    let copy = common::write_file(dir.path(), name, std::fs::read(input).unwrap());
    csv_text(&copy).unwrap()
}

#[test]
fn text_cells_and_headers_keep_a_leading_byte_order_mark() {
    let texts = [
        String::new(),
        "abc".into(),
        "abc".into(),
        "ab".into(),
        SWAPPED.into(),
        format!("{SWAPPED}a"),
        BOM.into(),
        format!("{BOM}a"),
        format!("a{BOM}b"),
        format!("{BOM}{BOM}{BOM}"),
        format!("{BOM}{SWAPPED}x"),
    ];
    let mut expected = format!("h,{BOM}b,{SWAPPED}c\n");
    for (index, text) in texts.iter().enumerate() {
        let tag = if index % 2 == 0 {
            format!("{BOM}v{}", index + 1)
        } else {
            format!("v{}", index + 1)
        };
        expected.push_str(&format!("{text},{tag},{text}\n"));
    }
    assert_eq!(csv_of("byte_order_marks.xls"), expected);
}

#[test]
fn a_marked_string_spanning_a_continue_record_is_kept() {
    let csv = csv_of("byte_order_marks_continued.xls");
    let lines: Vec<&str> = csv.lines().collect();
    assert_eq!(lines.len(), 63);
    assert_eq!(lines[61], format!("{BOM}{}", "z".repeat(400)));
    assert_eq!(lines[62], format!("{SWAPPED}{}", "w".repeat(400)));
}

#[test]
fn every_sheet_of_a_workbook_read_once_keeps_its_marked_strings() {
    let input = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/xls/byte_order_marks_sheets.xls");
    let dir = tempfile::tempdir().unwrap();
    let book = common::write_file(dir.path(), "sheets.xls", std::fs::read(input).unwrap());
    let mut shared = iqleb_core::share_archives(&[]);
    shared.share_workbooks(std::slice::from_ref(&book));
    let csv_of_sheet = |index| sheet_csv(&book, Some(SheetSelector::Index(index))).unwrap();
    assert_eq!(csv_of_sheet(0), format!("h\n{BOM}one\n{SWAPPED}two\n"));
    assert_eq!(csv_of_sheet(1), format!("h\n{SWAPPED}three\n{BOM}\n"));
    assert_eq!(iqleb_core::workbook_loads(&book), Some(1));
}

fn entry(text: &str, runs: u16, extension: usize) -> Entry {
    Entry {
        units: text.encode_utf16().collect(),
        runs,
        extension,
    }
}

#[test]
fn a_marked_string_crossing_continue_records_in_either_width_reads_whole() {
    let entries = vec![
        plain(&format!("{BOM}{}", "a".repeat(60))),
        plain(&format!(
            "{}{BOM}é\u{100}{}",
            "b".repeat(30),
            "c".repeat(20)
        )),
        plain(&format!("{SWAPPED}{}", "é".repeat(50))),
        plain(&format!("{BOM}tail")),
    ];
    assert_round_trip(&entries, 20..70);
}

#[test]
fn marked_strings_with_phonetic_data_or_formatting_runs_do_not_hide_the_next_one() {
    let entries = vec![
        entry(&format!("{BOM}a"), 0, 9),
        entry(&format!("{SWAPPED}b"), 3, 0),
        entry(&format!("{BOM}c"), 2, 5),
        plain(&format!("{SWAPPED}d")),
    ];
    assert_round_trip(&entries, 24..60);
}

#[test]
fn a_workbook_whose_only_mark_leads_one_string_keeps_it() {
    for mark in [BOM, SWAPPED] {
        let entries = [plain("one"), plain(&format!("{mark}two")), plain("three")];
        assert_round_trip(&entries, 24..60);
    }
}
