use crate::common::unqueued::convert;
use crate::common::{inspect, write_file};
use iqleb_core::{ConvertOptions, CsvOptions, OutputFormat};
use std::fmt::Write as _;
use std::path::Path;

const SAMPLE: usize = 10_000;
const PARALLEL_ROWS: usize = 9 * 1024 * 1024 / 4;

const ACCEPTED: [&str; 9] = [
    "+2.5",
    "+.5",
    "Infinity",
    "-Infinity",
    "INF",
    "inf",
    "+inf",
    "NaN",
    "+1e3",
];

const TEXT: [&str; 10] = [
    "+007",
    "+00.5",
    "0x1F",
    "+",
    "inf.",
    "-Infinityx",
    "+7",
    "+15551234567",
    "+0",
    "NA",
];

struct Read {
    ui_type: String,
    first: serde_json::Value,
    last: serde_json::Value,
    notes: usize,
}

fn read(dir: &Path, text: String, options: ConvertOptions) -> Read {
    let input = write_file(dir, "n.csv", text);
    let output = dir.join("n.jsonl");
    let options = ConvertOptions {
        to: OutputFormat::Jsonl,
        ..options
    };
    let report = convert(&input, &output, &options, |_| {}).unwrap();
    let text = std::fs::read_to_string(&output).unwrap();
    let row = |line: Option<&str>| {
        line.map_or(serde_json::Value::Null, |line| {
            serde_json::from_str::<serde_json::Value>(line).unwrap()["v"].clone()
        })
    };
    Read {
        ui_type: inspect(&input).columns[0].ui_type.to_string(),
        first: row(text.lines().next()),
        last: row(text.lines().last()),
        notes: report.notes.len(),
    }
}

fn early(dir: &Path, value: &str) -> Read {
    read(
        dir,
        format!("v\n{value}\n1.5\n2.5\n"),
        ConvertOptions::default(),
    )
}

fn late(dir: &Path, value: &str, rows: usize) -> Read {
    let mut text = String::from("v\n");
    for _ in 0..rows {
        text.push_str("1.5\n");
    }
    writeln!(text, "{value}").unwrap();
    read(dir, text, ConvertOptions::default())
}

#[test]
fn an_accepted_number_has_one_type_and_value_at_row_one_and_after_the_sample() {
    let dir = tempfile::tempdir().unwrap();
    for value in ACCEPTED {
        let first = early(dir.path(), value);
        let after = late(dir.path(), value, SAMPLE);
        assert_eq!(first.ui_type, "float", "{value:?}");
        assert_eq!(after.ui_type, "float", "{value:?}");
        let notes = usize::from(first.first.is_string());
        assert_eq!(first.notes, notes, "{value:?}");
        assert_eq!(after.notes, notes, "{value:?}");
        assert_eq!(first.first, after.last, "{value:?}");
    }
}

#[test]
fn a_code_has_one_type_and_text_at_row_one_and_after_the_sample() {
    let dir = tempfile::tempdir().unwrap();
    for value in TEXT {
        let first = early(dir.path(), value);
        let after = late(dir.path(), value, SAMPLE);
        assert_eq!(first.ui_type, "string", "{value:?}");
        assert_eq!(after.ui_type, "string", "{value:?}");
        assert_eq!(first.first, value, "{value:?}");
        assert_eq!(after.last, value, "{value:?}");
        assert_eq!(after.notes, 1, "{value:?}");
    }
}

#[test]
fn a_file_over_the_split_threshold_types_the_cell_like_a_small_file() {
    let dir = tempfile::tempdir().unwrap();
    for value in ["+2.5", "Infinity", "+7"] {
        let small = early(dir.path(), value);
        let big_late = late(dir.path(), value, PARALLEL_ROWS);
        let mut head = format!("v\n{value}\n");
        for _ in 0..PARALLEL_ROWS {
            head.push_str("1.5\n");
        }
        let big_first = read(dir.path(), head, ConvertOptions::default());
        assert_eq!(big_first.ui_type, small.ui_type, "{value:?}");
        assert_eq!(big_first.first, small.first, "{value:?}");
        assert_eq!(big_late.last, small.first, "{value:?}");
    }
}

#[test]
fn non_ascii_padded_and_empty_columns_and_all_strings_stay_text() {
    let dir = tempfile::tempdir().unwrap();
    for text in ["v\n\n\n", "v\n\u{a0}1.5\n2.5\n"] {
        let found = read(dir.path(), text.to_owned(), ConvertOptions::default());
        assert_eq!(found.ui_type, "string", "{text:?}");
    }
    let found = read(
        dir.path(),
        "v\n+2.5\n1.5\n".to_owned(),
        ConvertOptions {
            csv: CsvOptions {
                all_strings: true,
                ..Default::default()
            },
            ..Default::default()
        },
    );
    assert_eq!(found.first, "+2.5");
}
