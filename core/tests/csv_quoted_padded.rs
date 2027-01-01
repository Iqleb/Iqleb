use crate::common::unqueued::convert;
use crate::common::{inspect, write_file};
use iqleb_core::{ConvertOptions, CsvOptions, OutputFormat};
use std::fmt::Write as _;
use std::path::Path;

const SAMPLE: usize = 10_000;
const AFTER_SAMPLE: usize = SAMPLE + 50;
const PARALLEL_ROWS: usize = 9 * 1024 * 1024 / 4;

struct Read {
    jsonl: String,
    notes: usize,
}

fn read(dir: &Path, text: String, quote: Option<u8>) -> Read {
    let input = write_file(dir, "q.csv", text);
    let output = dir.join("q.jsonl");
    let options = ConvertOptions {
        to: OutputFormat::Jsonl,
        csv: CsvOptions {
            quote,
            ..Default::default()
        },
        ..Default::default()
    };
    let report = convert(&input, &output, &options, |_| {}).unwrap();
    Read {
        jsonl: std::fs::read_to_string(&output).unwrap(),
        notes: report.notes.len(),
    }
}

fn rows(cell: &str, at: usize, total: usize) -> String {
    let mut text = String::from("v\n");
    for row in 0..total {
        text.push_str(if row == at { cell } else { "1" });
        text.push('\n');
    }
    text
}

fn expected(value: &str, at: usize, total: usize) -> String {
    let mut text = String::new();
    for row in 0..total {
        let value = if row == at { value } else { "1" };
        writeln!(text, "{{\"v\":\"{value}\"}}").unwrap();
    }
    text
}

const PADDED: [(&str, &str); 7] = [
    ("\" 1\"", " 1"),
    ("\"2 \"", "2 "),
    ("\" 1 \"", " 1 "),
    ("\"\t1\"", "\\t1"),
    ("\" 2.5\"", " 2.5"),
    ("\" -3\"", " -3"),
    ("\"-3.5 \"", "-3.5 "),
];

#[test]
fn a_quoted_padded_cell_is_text_and_keeps_its_bytes() {
    let dir = tempfile::tempdir().unwrap();
    for (cell, value) in PADDED {
        let found = read(dir.path(), format!("v\n{cell}\n1\n"), None);
        assert_eq!(
            found.jsonl,
            format!("{{\"v\":\"{value}\"}}\n{{\"v\":\"1\"}}\n")
        );
        assert_eq!(found.notes, 0, "{cell}");
        let input = write_file(dir.path(), "i.csv", format!("v\n{cell}\n1\n"));
        assert_eq!(
            inspect(&input).columns[0].ui_type.to_string(),
            "string",
            "{cell}"
        );
    }
}

#[test]
fn only_the_column_with_the_quoted_padded_cell_becomes_text() {
    let dir = tempfile::tempdir().unwrap();
    let found = read(dir.path(), "a,v\n1,\" 1\"\n2,3\n".into(), None);
    assert_eq!(
        found.jsonl,
        "{\"a\":1,\"v\":\" 1\"}\n{\"a\":2,\"v\":\"3\"}\n"
    );
}

#[test]
fn quoted_numbers_without_padding_and_unquoted_padding_stay_numbers() {
    let dir = tempfile::tempdir().unwrap();
    for (text, jsonl) in [
        ("v\n\"1\"\n\"2\"\n", "{\"v\":1}\n{\"v\":2}\n"),
        ("v\n\"1\"\n\"\"\n", "{\"v\":1}\n{\"v\":null}\n"),
        ("v\n 1\n2 \n", "{\"v\":1}\n{\"v\":2}\n"),
        ("v\n\"1\"\n 2 \n", "{\"v\":1}\n{\"v\":2}\n"),
        ("v\n\"-1.5\"\n\t2\n", "{\"v\":-1.5}\n{\"v\":2.0}\n"),
    ] {
        let found = read(dir.path(), text.into(), None);
        assert_eq!(found.jsonl, jsonl, "{text:?}");
        assert_eq!(found.notes, 0, "{text:?}");
    }
}

#[test]
fn a_quoted_padded_cell_has_one_outcome_at_every_row_of_a_sequential_read() {
    let dir = tempfile::tempdir().unwrap();
    for (at, notes) in [(0, 0), (SAMPLE - 2, 0), (SAMPLE, 1), (AFTER_SAMPLE - 1, 1)] {
        let found = read(dir.path(), rows("\" 1 \"", at, AFTER_SAMPLE), None);
        assert_eq!(found.jsonl, expected(" 1 ", at, AFTER_SAMPLE), "{at}");
        assert_eq!(found.notes, notes, "{at}");
    }
}

#[test]
fn a_quoted_padded_cell_has_one_outcome_at_every_row_of_a_parallel_read() {
    let dir = tempfile::tempdir().unwrap();
    for (at, notes) in [(0, 0), (SAMPLE - 2, 0), (SAMPLE, 1), (PARALLEL_ROWS - 1, 1)] {
        let found = read(dir.path(), rows("\"2 \"", at, PARALLEL_ROWS), None);
        assert_eq!(found.jsonl, expected("2 ", at, PARALLEL_ROWS), "{at}");
        assert_eq!(found.notes, notes, "{at}");
    }
}

#[test]
fn a_custom_quote_character_decides_what_is_quoted() {
    let dir = tempfile::tempdir().unwrap();
    let found = read(dir.path(), "v\n' 1'\n1\n".into(), Some(b'\''));
    assert_eq!(found.jsonl, "{\"v\":\" 1\"}\n{\"v\":\"1\"}\n");
    let found = read(dir.path(), "v\n'1'\n 2\n".into(), Some(b'\''));
    assert_eq!(found.jsonl, "{\"v\":1}\n{\"v\":2}\n");
    let found = read(dir.path(), "v\n\" 1\"\n2\n".into(), Some(b'\''));
    assert_eq!(found.jsonl, "{\"v\":\"\\\" 1\\\"\"}\n{\"v\":\"2\"}\n");
}
