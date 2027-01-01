use crate::xls_formula_string_continue::{formula_text, record, write_workbook, Sheet};

use iqleb_core::{convert, ConvertOptions, OutputFormat};
use std::path::Path;

const BOM: char = '\u{feff}';
const SWAPPED: char = '\u{fffe}';

pub(super) fn wide_label(row: u16, column: u16, text: &str) -> Vec<u8> {
    let units: Vec<u16> = text.encode_utf16().collect();
    let mut body = row.to_le_bytes().to_vec();
    body.extend(column.to_le_bytes());
    body.extend([0, 0]);
    body.extend((units.len() as u16).to_le_bytes());
    body.push(1);
    for unit in units {
        body.extend(unit.to_le_bytes());
    }
    record(0x0204, &body)
}

fn rich_label(row: u16, column: u16, text: &str) -> Vec<u8> {
    let units: Vec<u16> = text.encode_utf16().collect();
    let mut body = row.to_le_bytes().to_vec();
    body.extend(column.to_le_bytes());
    body.extend([0, 0]);
    body.extend((units.len() as u16).to_le_bytes());
    body.push(1);
    for unit in units {
        body.extend(unit.to_le_bytes());
    }
    body.extend(1u16.to_le_bytes());
    body.extend([0, 0, 0, 0]);
    record(0x00D6, &body)
}

fn continued_label(row: u16, column: u16, text: &str) -> Vec<u8> {
    let units: Vec<u16> = text.encode_utf16().collect();
    let room = 4000;
    let mut body = row.to_le_bytes().to_vec();
    body.extend(column.to_le_bytes());
    body.extend([0, 0]);
    body.extend((units.len() as u16).to_le_bytes());
    body.push(1);
    for unit in &units[..room] {
        body.extend(unit.to_le_bytes());
    }
    let mut out = record(0x0204, &body);
    let mut rest = vec![1u8];
    for unit in &units[room..] {
        rest.extend(unit.to_le_bytes());
    }
    out.extend(record(0x003C, &rest));
    out
}

fn six() -> Vec<String> {
    vec![
        BOM.to_string(),
        "abc".into(),
        "abc".into(),
        "ab".into(),
        SWAPPED.to_string(),
        format!("{SWAPPED}a"),
    ]
}

fn extra() -> Vec<String> {
    vec![
        format!("{BOM}a"),
        format!("a{BOM}b"),
        format!("{BOM}{BOM}{BOM}"),
        format!("{BOM}{SWAPPED}x"),
        format!("{SWAPPED}{BOM}"),
    ]
}

fn read(dir: &Path, cells: Vec<Vec<u8>>, to: OutputFormat, name: &str) -> String {
    let book = write_workbook(
        dir,
        &[Sheet {
            name: "S",
            visibility: 0,
            cells,
        }],
    );
    let output = dir.join(name);
    let options = ConvertOptions {
        to,
        ..Default::default()
    };
    convert(&book, &output, &options, |_| {}).unwrap();
    std::fs::read_to_string(output).unwrap()
}

fn rows_of(texts: &[String], cell: impl Fn(u16, u16, &str) -> Vec<u8>) -> Vec<Vec<u8>> {
    let mut cells = vec![
        wide_label(0, 0, &format!("{BOM}h")),
        wide_label(0, 1, &format!("{SWAPPED}t")),
    ];
    for (index, text) in texts.iter().enumerate() {
        let row = index as u16 + 1;
        cells.push(cell(row, 0, text));
        cells.push(wide_label(row, 1, &format!("tag{index}")));
    }
    cells
}

fn expected_csv(texts: &[String]) -> String {
    let mut csv = format!("\"{BOM}h\",{SWAPPED}t\n");
    for (index, text) in texts.iter().enumerate() {
        csv.push_str(&format!("{text},tag{index}\n"));
    }
    csv
}

fn shape(csv: &str) -> Vec<(String, usize)> {
    csv.lines()
        .map(|line| (line.chars().take(3).collect(), line.chars().count()))
        .collect()
}

fn assert_csv(actual: &str, expected: &str) {
    assert_eq!(shape(actual), shape(expected));
    assert!(actual == expected);
}

fn all() -> Vec<String> {
    [six(), extra()].concat()
}

#[test]
fn label_cells_and_headers_keep_a_leading_byte_order_mark() {
    let dir = tempfile::tempdir().unwrap();
    let texts = all();
    let csv = read(
        dir.path(),
        rows_of(&texts, wide_label),
        OutputFormat::Csv,
        "o.csv",
    );
    assert_csv(&csv, &expected_csv(&texts));
}

#[test]
fn single_fragment_formula_results_keep_a_leading_byte_order_mark() {
    let dir = tempfile::tempdir().unwrap();
    let texts = all();
    let csv = read(
        dir.path(),
        rows_of(&texts, formula_text),
        OutputFormat::Csv,
        "o.csv",
    );
    assert_csv(&csv, &expected_csv(&texts));
}

#[test]
fn continued_formula_results_keep_a_leading_byte_order_mark() {
    let dir = tempfile::tempdir().unwrap();
    let texts = vec![
        format!("{BOM}{}", "z".repeat(9000)),
        format!("{SWAPPED}{}", "w".repeat(9000)),
        format!("{BOM}{}", "é".repeat(9000)),
    ];
    let csv = read(
        dir.path(),
        rows_of(&texts, formula_text),
        OutputFormat::Csv,
        "o.csv",
    );
    assert_csv(&csv, &expected_csv(&texts));
}

#[test]
fn rich_text_labels_keep_a_leading_byte_order_mark() {
    let dir = tempfile::tempdir().unwrap();
    let texts = all();
    let csv = read(
        dir.path(),
        rows_of(&texts, rich_label),
        OutputFormat::Csv,
        "o.csv",
    );
    assert_csv(&csv, &expected_csv(&texts));
}

#[test]
fn a_label_continued_in_a_second_record_is_kept_whole() {
    let dir = tempfile::tempdir().unwrap();
    let texts = vec![
        format!("{BOM}{}", "k".repeat(4500)),
        format!("{SWAPPED}{}", "m".repeat(4500)),
    ];
    let csv = read(
        dir.path(),
        rows_of(&texts, continued_label),
        OutputFormat::Csv,
        "o.csv",
    );
    assert_csv(&csv, &expected_csv(&texts));
}

#[test]
fn labels_and_formula_results_not_starting_with_a_mark_are_untouched() {
    let dir = tempfile::tempdir().unwrap();
    let texts = [
        "plain".to_string(),
        format!("é{BOM}"),
        format!("日{SWAPPED}"),
        String::new(),
    ];
    let mut expected = String::from("h,t\n");
    let mut cells = vec![wide_label(0, 0, "h"), wide_label(0, 1, "t")];
    for (index, text) in texts.iter().enumerate() {
        let row = index as u16 + 1;
        cells.push(wide_label(row, 0, text));
        cells.push(formula_text(row, 1, text));
        expected.push_str(&format!("{text},{text}\n"));
    }
    let csv = read(dir.path(), cells, OutputFormat::Csv, "o.csv");
    assert_csv(&csv, &expected);
}

#[test]
fn json_lines_output_carries_the_same_text() {
    let dir = tempfile::tempdir().unwrap();
    let texts = all();
    let jsonl = read(
        dir.path(),
        rows_of(&texts, wide_label),
        OutputFormat::Jsonl,
        "o.jsonl",
    );
    let rows: Vec<serde_json::Value> = jsonl
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(rows.len(), texts.len());
    for (row, text) in rows.iter().zip(&texts) {
        assert_eq!(row[format!("{BOM}h").as_str()].as_str().unwrap(), text);
    }
}

#[test]
fn a_marked_label_followed_by_an_oversized_run_of_continue_records_is_left_to_the_reader() {
    let dir = tempfile::tempdir().unwrap();
    let mut cells = vec![wide_label(0, 0, "h"), wide_label(1, 0, &format!("{BOM}ab"))];
    for _ in 0..32 {
        cells.push(record(0x003C, &[0u8; 8192]));
    }
    let csv = read(dir.path(), cells, OutputFormat::Csv, "o.csv");
    assert_csv(&csv, &format!("h\n{BOM}ab\n"));
}

fn split_label(row: u16, column: u16, first: &str, rest: &str) -> Vec<u8> {
    let units: Vec<u16> = first.encode_utf16().collect();
    let characters = units.len() + rest.encode_utf16().count();
    let mut body = row.to_le_bytes().to_vec();
    body.extend(column.to_le_bytes());
    body.extend([0, 0]);
    body.extend((characters as u16).to_le_bytes());
    body.push(1);
    body.extend(units.iter().flat_map(|unit| unit.to_le_bytes()));
    let mut out = record(0x0204, &body);
    let mut tail = vec![1u8];
    tail.extend(rest.encode_utf16().flat_map(u16::to_le_bytes));
    out.extend(record(0x003C, &tail));
    out
}

fn csv_with_continuation(bytes: usize) -> String {
    let dir = tempfile::tempdir().unwrap();
    let label = split_label(1, 0, &format!("{BOM}a"), "b");
    let mut left = bytes - (label.len() - 8);
    let mut cells = vec![wide_label(0, 0, "h"), label];
    while left > 0 {
        let take = left.min(8192);
        cells.push(record(0x003C, &vec![0u8; take]));
        left -= take;
    }
    read(dir.path(), cells, OutputFormat::Csv, "o.csv")
}

#[test]
fn a_marked_label_is_kept_up_to_exactly_the_continuation_limit_and_not_beyond() {
    let limit = 1 << 18;
    assert_csv(&csv_with_continuation(limit), &format!("h\n{BOM}ab\n"));
    assert_csv(&csv_with_continuation(limit + 1), &format!("h\n{BOM}a\n"));
}
