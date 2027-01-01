use crate::common::options::options_for;
use crate::common::unqueued::convert;
use crate::common::{inspect, write_file};
use iqleb_core::OutputFormat;
use std::fmt::Write as _;
use std::path::Path;

const SAMPLE: usize = 10_000;
const PARALLEL_ROWS: usize = 9 * 1024 * 1024 / 4;

const CELLS: [&str; 7] = [
    "\u{661}.5",
    "\u{ff11}.5",
    "\u{967}.5",
    "2.\u{665}",
    "\u{663}e\u{665}",
    "1e\u{665}",
    "\u{661}\u{662}",
];

struct Read {
    ui_type: String,
    first: serde_json::Value,
    last: serde_json::Value,
    notes: usize,
}

fn read(dir: &Path, text: String, to: OutputFormat) -> Read {
    let input = write_file(dir, "n.csv", text);
    let output = dir.join(format!("n.{}", to.extension()));
    let options = options_for(to);
    let report = convert(&input, &output, &options, |_| {}).unwrap();
    let (first, last) = if to == OutputFormat::Jsonl {
        let text = std::fs::read_to_string(&output).unwrap();
        let row =
            |line: &str| serde_json::from_str::<serde_json::Value>(line).unwrap()["v"].clone();
        (
            row(text.lines().next().unwrap()),
            row(text.lines().last().unwrap()),
        )
    } else {
        (serde_json::Value::Null, serde_json::Value::Null)
    };
    Read {
        ui_type: inspect(&input).columns[0].ui_type.to_string(),
        first,
        last,
        notes: report.notes.len(),
    }
}

fn early(dir: &Path, cell: &str, to: OutputFormat) -> Read {
    read(dir, format!("v\n{cell}\n2.5\n"), to)
}

fn padded(cell: &str, rows: usize, at_end: bool) -> String {
    let mut text = String::from("v\n");
    if !at_end {
        writeln!(text, "{cell}").unwrap();
    }
    for _ in 0..rows {
        text.push_str("1.5\n");
    }
    if at_end {
        writeln!(text, "{cell}").unwrap();
    }
    text
}

#[test]
fn a_float_column_with_a_non_ascii_digit_cell_is_text_with_no_note_in_every_output() {
    let dir = tempfile::tempdir().unwrap();
    for cell in CELLS {
        for to in [
            OutputFormat::Jsonl,
            OutputFormat::Parquet,
            OutputFormat::Tsv,
            OutputFormat::Arrow,
        ] {
            let found = early(dir.path(), cell, to);
            assert_eq!(found.ui_type, "string", "{cell:?} {to:?}");
            assert_eq!(found.notes, 0, "{cell:?} {to:?}");
            if to == OutputFormat::Jsonl {
                assert_eq!(found.first, cell, "{cell:?}");
            }
        }
    }
}

#[test]
fn an_ascii_float_column_still_types_as_float() {
    let dir = tempfile::tempdir().unwrap();
    let found = early(dir.path(), "1.5", OutputFormat::Jsonl);
    assert_eq!(found.ui_type, "float");
    assert_eq!(found.notes, 0);
    assert_eq!(found.first, 1.5);
}

#[test]
fn a_non_ascii_digit_cell_after_the_sample_widens_with_the_note() {
    let dir = tempfile::tempdir().unwrap();
    for cell in CELLS {
        let found = read(dir.path(), padded(cell, SAMPLE, true), OutputFormat::Jsonl);
        assert_eq!(found.ui_type, "string", "{cell:?}");
        assert_eq!(found.notes, 1, "{cell:?}");
        assert_eq!(found.last, cell, "{cell:?}");
    }
}

#[test]
fn a_file_over_the_split_threshold_types_the_cell_like_a_small_file() {
    let dir = tempfile::tempdir().unwrap();
    for cell in &CELLS[..3] {
        let first = read(
            dir.path(),
            padded(cell, PARALLEL_ROWS, false),
            OutputFormat::Jsonl,
        );
        assert_eq!(first.ui_type, "string", "{cell:?}");
        assert_eq!(first.notes, 0, "{cell:?}");
        assert_eq!(first.first, *cell, "{cell:?}");
        let late = read(
            dir.path(),
            padded(cell, PARALLEL_ROWS, true),
            OutputFormat::Jsonl,
        );
        assert_eq!(late.notes, 1, "{cell:?}");
        assert_eq!(late.last, *cell, "{cell:?}");
    }
}

#[test]
fn a_boolean_column_with_a_unicode_folded_spelling_is_text_with_no_note() {
    let dir = tempfile::tempdir().unwrap();
    let found = read(
        dir.path(),
        "v\ntrue\nfal\u{17f}e\n".to_owned(),
        OutputFormat::Jsonl,
    );
    assert_eq!(found.ui_type, "string");
    assert_eq!(found.notes, 0);
    assert_eq!(found.last, "fal\u{17f}e");
}
