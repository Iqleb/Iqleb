use crate::common::unqueued::convert;
use crate::common::write_file;
use iqleb_core::{
    verify_output, ConvertOptions, CsvOptions, DelimitedOutputOptions, LineEnding, OutputFormat,
};
use serde_json::{json, Value};
use std::path::Path;

const CELLS: [&str; 12] = [
    "x,y",
    "p;q",
    "a|b",
    "t\tu",
    " 5",
    "7 ",
    "say \"hi\"",
    "two\nlines",
    "#note",
    " lead",
    "plain",
    "\u{FDD0}12\u{FDD0}",
];

fn table(rows: usize) -> Vec<Vec<String>> {
    (0..rows)
        .map(|row| {
            (0..3)
                .map(|col| CELLS[(row * 3 + col * 5 + row / 7) % CELLS.len()].to_string())
                .collect()
        })
        .collect()
}

fn jsonl(rows: &[Vec<String>]) -> String {
    rows.iter()
        .map(|row| {
            let object: serde_json::Map<String, Value> = row
                .iter()
                .enumerate()
                .map(|(at, cell)| (format!("c{at}"), json!(cell)))
                .collect();
            format!("{}\n", Value::Object(object))
        })
        .collect()
}

fn parse(text: &str, delimiter: char) -> Vec<Vec<String>> {
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut cell = String::new();
    let mut quoted = false;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match (quoted, c) {
            (true, '"') if chars.peek() == Some(&'"') => {
                cell.push('"');
                chars.next();
            }
            (true, '"') => quoted = false,
            (false, '"') if cell.is_empty() => quoted = true,
            (false, c) if c == delimiter => row.push(std::mem::take(&mut cell)),
            (false, '\n') => {
                row.push(std::mem::take(&mut cell));
                rows.push(std::mem::take(&mut row));
            }
            (_, c) => cell.push(c),
        }
    }
    rows
}

fn write(dir: &Path, rows: &[Vec<String>], delimiter: u8) -> (std::path::PathBuf, String) {
    let input = write_file(dir, "in.jsonl", jsonl(rows));
    let output = dir.join(format!("out-{delimiter}.txt"));
    let options = ConvertOptions {
        to: OutputFormat::DelimitedText,
        delimited: DelimitedOutputOptions {
            delimiter: Some(delimiter),
            header: false,
            line_ending: LineEnding::Lf,
        },
        ..Default::default()
    };
    convert(&input, &output, &options, |_| {}).unwrap();
    let text = std::fs::read_to_string(&output).unwrap();
    (output, text)
}

#[test]
fn every_accepted_delimiter_writes_the_same_cells() {
    let rows = table(1300);
    let dir = tempfile::tempdir().unwrap();
    let delimiters = (0x20..0x7f).chain(*b"\t").filter(|&b| b != b'"');
    for delimiter in delimiters {
        let (_, text) = write(dir.path(), &rows, delimiter);
        assert_eq!(
            parse(&text, delimiter as char),
            rows,
            "delimiter {delimiter}"
        );
    }
}

#[test]
fn a_digit_delimiter_quotes_a_set_aside_cell_once() {
    let dir = tempfile::tempdir().unwrap();
    let rows = vec![vec!["k".to_string(), "x,y".to_string()]];
    let (_, text) = write(dir.path(), &rows, b'0');
    assert_eq!(text, "k0\"x,y\"\n");
}

#[test]
fn a_cell_that_looks_like_a_placeholder_is_written_unchanged() {
    let dir = tempfile::tempdir().unwrap();
    let looks = [
        "\u{FDD0}",
        "\u{FDD0}0",
        "\u{FDD0}0\u{FDD0}",
        "\u{FDD0}\u{FDD0}7\u{FDD0}\u{FDD0}",
        "\u{FDD1}\u{FDD2}",
    ];
    let rows: Vec<Vec<String>> = looks
        .iter()
        .map(|l| vec![l.to_string(), "x,y".to_string()])
        .collect();
    for delimiter in *b";012" {
        let (_, text) = write(dir.path(), &rows, delimiter);
        assert_eq!(parse(&text, delimiter as char), rows, "{delimiter}");
    }
}

#[test]
fn verify_accepts_a_digit_delimited_output() {
    let dir = tempfile::tempdir().unwrap();
    let rows = table(40);
    let input = write_file(dir.path(), "in.jsonl", jsonl(&rows));
    for digit in b'0'..=b'9' {
        let output = dir.path().join(format!("verify-{digit}.txt"));
        let delimited = DelimitedOutputOptions {
            delimiter: Some(digit),
            ..Default::default()
        };
        let options = ConvertOptions {
            to: OutputFormat::DelimitedText,
            delimited: delimited.clone(),
            ..Default::default()
        };
        convert(&input, &output, &options, |_| {}).unwrap();
        verify_output(
            &input,
            &output,
            OutputFormat::DelimitedText,
            rows.len() as u64,
            None,
            &CsvOptions::default(),
            &delimited,
        )
        .unwrap();
    }
}
