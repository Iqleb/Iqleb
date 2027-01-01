use crate::common::unqueued::convert;
use crate::common::write_file;
use iqleb_core::{
    inspect, ConvertOptions, CsvOptions, DelimitedOutputOptions, LineEnding, OutputFormat,
};
use serde_json::{json, Value};
use std::path::Path;

fn jsonl(columns: &[Vec<String>]) -> String {
    let rows = columns[0].len();
    (0..rows)
        .map(|row| {
            let object: serde_json::Map<String, Value> = columns
                .iter()
                .enumerate()
                .map(|(at, column)| (format!("c{at}"), json!(column[row])))
                .collect();
            format!("{}\n", Value::Object(object))
        })
        .collect()
}

fn options(to: OutputFormat, delimiter: Option<u8>, ending: LineEnding) -> ConvertOptions {
    ConvertOptions {
        to,
        csv: CsvOptions {
            delimiter,
            ..Default::default()
        },
        delimited: DelimitedOutputOptions {
            delimiter: delimiter.filter(|_| to != OutputFormat::Jsonl),
            line_ending: ending,
            ..Default::default()
        },
        ..Default::default()
    }
}

fn written(dir: &Path, columns: &[Vec<String>], to: OutputFormat, delimiter: Option<u8>) -> String {
    let input = write_file(dir, "in.jsonl", jsonl(columns));
    let output = dir.join(format!("out.{}", to.extension()));
    convert(
        &input,
        &output,
        &options(to, delimiter, LineEnding::Lf),
        |_| {},
    )
    .unwrap();
    std::fs::read_to_string(output).unwrap()
}

fn read_back(dir: &Path, text: &str, name: &str, delimiter: Option<u8>) -> String {
    let input = write_file(dir, name, text);
    let output = dir.join("back.jsonl");
    convert(
        &input,
        &output,
        &options(OutputFormat::Jsonl, delimiter, LineEnding::Lf),
        |_| {},
    )
    .unwrap();
    std::fs::read_to_string(output).unwrap()
}

const TARGETS: [(OutputFormat, Option<u8>, &str); 4] = [
    (OutputFormat::Csv, None, "back.csv"),
    (OutputFormat::Tsv, None, "back.tsv"),
    (OutputFormat::Psv, None, "back.psv"),
    (OutputFormat::DelimitedText, Some(b';'), "back.txt"),
];

fn column(cells: &[&str]) -> Vec<String> {
    cells.iter().map(|c| c.to_string()).collect()
}

#[test]
fn padded_text_that_reads_as_a_number_survives_every_delimited_writer() {
    for (to, delimiter, name) in TARGETS {
        let dir = tempfile::tempdir().unwrap();
        let columns = [
            column(&[" 1", "2 ", "\t3.5", " 1 ", " 1e5", " NaN", "x"]),
            column(&[" 1", "2 ", "\t3.5", " 1 ", " 1e5", " NaN", "-7 "]),
        ];
        let text = written(dir.path(), &columns, to, delimiter);
        let back = read_back(dir.path(), &text, name, delimiter);
        assert_eq!(back, jsonl(&columns), "{name}: {text:?}");
    }
}

#[test]
fn a_single_padded_number_column_stays_text() {
    for (to, delimiter, name) in TARGETS {
        let dir = tempfile::tempdir().unwrap();
        let columns = [column(&[" 1", "2 "])];
        let text = written(dir.path(), &columns, to, delimiter);
        let output = dir.path().join(name);
        std::fs::write(&output, &text).unwrap();
        let info = inspect(&output, None).unwrap();
        assert_eq!(info.columns[0].ui_type.to_string(), "string", "{name}");
        assert_eq!(
            read_back(dir.path(), &text, name, delimiter),
            jsonl(&columns)
        );
    }
}

#[test]
fn only_padded_cells_the_reader_would_retype_are_quoted() {
    let dir = tempfile::tempdir().unwrap();
    let quoted = [
        " 1", "2 ", "\t3.5", " 1 ", "-7 ", " 1e5", " NaN", " inf", " .5", " 5.", "+2.5 ",
    ];
    let bare = [
        " a",
        "b ",
        " ",
        "  ",
        " true",
        " 2024-01-02",
        " 0x1F",
        " 007",
        "+7 ",
        "\u{a0}1",
        "1\u{2003}",
        " 1 2",
        " 12345678901234567890",
        "1",
    ];
    for cell in quoted {
        let text = written(dir.path(), &[column(&[cell])], OutputFormat::Csv, None);
        assert_eq!(text, format!("c0\n\"{cell}\"\n"), "{cell:?}");
    }
    for cell in bare {
        let text = written(dir.path(), &[column(&[cell])], OutputFormat::Csv, None);
        assert_eq!(text, format!("c0\n{cell}\n"), "{cell:?}");
    }
}

#[test]
fn numeric_cells_and_unpadded_text_are_written_as_before() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "n.jsonl", "{\"i\":1,\"f\":2.5,\"s\":\"a b\"}\n");
    let output = dir.path().join("n.csv");
    convert(
        &input,
        &output,
        &options(OutputFormat::Csv, None, LineEnding::Lf),
        |_| {},
    )
    .unwrap();
    assert_eq!(
        std::fs::read_to_string(output).unwrap(),
        "i,f,s\n1,2.5,a b\n"
    );
}

#[test]
fn a_padded_cell_with_the_delimiter_inside_is_quoted_once() {
    let dir = tempfile::tempdir().unwrap();
    let text = written(
        dir.path(),
        &[column(&[" 1,5", "x"])],
        OutputFormat::Csv,
        None,
    );
    assert_eq!(text, "c0\n\" 1,5\"\nx\n");
}

#[test]
fn padded_cells_keep_their_quotes_with_crlf_and_without_a_header() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "p.jsonl", "{\"a\":\" 1\",\"b\":\"x\"}\n");
    let output = dir.path().join("p.csv");
    let mut options = options(OutputFormat::Csv, None, LineEnding::Crlf);
    options.delimited.header = false;
    convert(&input, &output, &options, |_| {}).unwrap();
    assert_eq!(std::fs::read_to_string(output).unwrap(), "\" 1\",x\r\n");
}

#[test]
fn a_cell_holding_the_internal_marker_does_not_confuse_the_writer() {
    let dir = tempfile::tempdir().unwrap();
    let cells = ["\u{FDD0}0\u{FDD0}", " 1", "\u{FDD0}"];
    let columns = [column(&cells)];
    let text = written(dir.path(), &columns, OutputFormat::Csv, None);
    assert_eq!(text, "c0\n\u{FDD0}0\u{FDD0}\n\" 1\"\n\u{FDD0}\n",);
}

fn next(state: &mut u64) -> u64 {
    *state = state
        .wrapping_mul(6364136223846793005)
        .wrapping_add(1442695040888963407);
    *state >> 33
}

const NUMBERS: [&str; 6] = ["1", "42", "-3", "3.5", "1e5", "NaN"];
const ASCII_PADS: [&str; 4] = ["", " ", "\t", "  "];
const ALL_PADS: [&str; 5] = ["", " ", "\t", "  ", "\u{a0}"];
const OTHERS: [&str; 6] = ["a", "true", "2024-01-02", "007", "0x1F", "x y"];

fn random_cell(state: &mut u64, bodies: &[&[&str]], pads: &[&str]) -> String {
    let pool = bodies[next(state) as usize % bodies.len()];
    let body = pool[next(state) as usize % pool.len()];
    let lead = pads[next(state) as usize % pads.len()];
    let trail = pads[next(state) as usize % pads.len()];
    format!("{lead}{body}{trail}")
}

#[test]
fn a_randomised_corpus_round_trips_through_every_delimited_writer() {
    let mut state = 0x2202_u64;
    let columns: Vec<Vec<String>> = (0..100)
        .map(|at| {
            let mixed = at % 2 == 0;
            let pools: &[&[&str]] = if mixed {
                &[&NUMBERS, &OTHERS]
            } else {
                &[&NUMBERS]
            };
            let mut cells: Vec<String> = (0..24)
                .map(|_| {
                    random_cell(
                        &mut state,
                        pools,
                        if mixed { &ALL_PADS } else { &ASCII_PADS },
                    )
                })
                .collect();
            cells[0] = if mixed { "anchor" } else { " 1" }.to_string();
            cells
        })
        .collect();
    for (to, delimiter, name) in TARGETS {
        let dir = tempfile::tempdir().unwrap();
        let text = written(dir.path(), &columns, to, delimiter);
        let back = read_back(dir.path(), &text, name, delimiter);
        assert_eq!(back, jsonl(&columns), "{name}");
    }
}

#[test]
fn many_batches_write_one_header_and_every_row() {
    const ROWS: usize = 100_000;
    for padded_at in [None, Some(0), Some(ROWS - 1)] {
        let dir = tempfile::tempdir().unwrap();
        let cells: Vec<String> = (0..ROWS)
            .map(|row| if Some(row) == padded_at { " 1" } else { "x" }.to_string())
            .collect();
        let text = written(dir.path(), &[cells], OutputFormat::Csv, None);
        assert_eq!(text.lines().count(), ROWS + 1, "{padded_at:?}");
        assert_eq!(
            text.lines().filter(|l| *l == "c0").count(),
            1,
            "{padded_at:?}"
        );
        assert_eq!(text.matches("\" 1\"").count(), padded_at.iter().count());
    }
}

#[test]
fn a_header_name_holding_the_marker_survives_next_to_padded_numbers() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "h.jsonl", "{\"\u{FDD0}\":\" 1\",\"b\":\"x\"}\n");
    let output = dir.path().join("h.csv");
    convert(
        &input,
        &output,
        &options(OutputFormat::Csv, None, LineEnding::Lf),
        |_| {},
    )
    .unwrap();
    assert_eq!(
        std::fs::read_to_string(output).unwrap(),
        "\u{FDD0},b\n\" 1\",x\n"
    );
}
