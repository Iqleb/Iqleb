use arrow::array::RecordBatch;
use arrow::compute::concat_batches;
use arrow::datatypes::{DataType, Field, Schema, SchemaRef};
use std::io::Read;
use std::path::Path;
use std::sync::Arc;

use super::super::text_parallel;
use super::cutter::{Cut, Cutter};
use super::dialect::arrow_format;
use super::padding::QuotedPadding;
use super::plain::Batches;
use super::plain_batch::plain_batch;
use super::precision::tallies;
use super::quotes::QuoteTrip;
use super::sequential::Sequential;
use super::test_support::no_padding;
use crate::convert::admission::batch_bytes;
use crate::format::{CsvOptions, InputFormat};
use crate::test_support::Xorshift;
use crate::types::UiType;

fn schema() -> SchemaRef {
    let kinds = [
        UiType::Integer.arrow_type(),
        UiType::Float.arrow_type(),
        UiType::Boolean.arrow_type(),
        UiType::Date.arrow_type(),
        UiType::Timestamp.arrow_type(),
        DataType::Utf8,
    ];
    Arc::new(Schema::new(
        kinds
            .into_iter()
            .enumerate()
            .map(|(at, kind)| Field::new(format!("c{at}"), kind, true))
            .collect::<Vec<_>>(),
    ))
}

fn sequential(path: &Path, csv: &CsvOptions, schema: &SchemaRef) -> Sequential {
    Sequential {
        path: path.to_path_buf(),
        format: InputFormat::Csv,
        csv: csv.clone(),
        schema: schema.clone(),
        delimiter: b',',
        directive_len: 0,
        arrow_format: arrow_format(csv, b',').unwrap(),
        quotes: QuoteTrip::default(),
        padding: QuotedPadding::new(path, csv, b',', 0),
        precision: tallies(schema),
        scan: None,
    }
}

struct Outcome {
    sizes: Vec<(usize, usize)>,
    table: RecordBatch,
    refusal: Option<String>,
}

fn outcome(schema: &SchemaRef, batches: Batches) -> Outcome {
    let (mut read, mut refusal) = (Vec::new(), None);
    for batch in batches {
        match batch {
            Ok(batch) => read.push(batch),
            Err(error) => {
                refusal = Some(error.to_string());
                break;
            }
        }
    }
    Outcome {
        sizes: read
            .iter()
            .map(|batch| (batch.num_rows(), batch_bytes(batch)))
            .collect(),
        table: concat_batches(schema, &read).unwrap(),
        refusal,
    }
}

fn both(schema: &SchemaRef, content: &[u8], has_header: bool, workers: usize) -> [Outcome; 2] {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("table.csv");
    std::fs::write(&path, content).unwrap();
    let csv = CsvOptions {
        has_header,
        ..CsvOptions::default()
    };
    let stamp = text_parallel::stamp(&path).unwrap();
    let (expected, _) = sequential(&path, &csv, schema).batches(0).unwrap();
    let (actual, _) = sequential(&path, &csv, schema)
        .plain(workers, stamp)
        .unwrap();
    [outcome(schema, expected), outcome(schema, actual)]
}

const CELLS: [&[&str]; 6] = [
    &[
        "0",
        "-0",
        "7",
        "-12",
        "9223372036854775807",
        "123456789012345678",
        " 12 ",
        "\"5\"",
        "",
    ],
    &[
        "0.1",
        "-0",
        "1e5",
        ".5",
        "5.",
        "inf",
        "nan",
        "+2.5",
        "0.12345678901234567",
        "1234567890.123456789",
        "123456.789012",
        "\"1.5\"",
        "",
    ],
    &["true", "false", "TRUE", "False", "\"true\"", ""],
    &[
        "2024-02-29",
        "1999-12-31",
        "0001-01-01",
        "9999-12-31",
        "\"2020-01-01\"",
        "",
    ],
    &[
        "2024-02-29T23:59:59.123456",
        "2024-01-01 00:00:00",
        "2024-01-01T00:00:00Z",
        "2024-01-01T00:00:00.5",
        "2024-01-01T00:00",
        "1969-12-31T23:59:59.999999",
        "",
    ],
    &[
        "plain",
        "\"a,b\"",
        "\"line\nbreak\"",
        "\"say \"\"hi\"\"\"",
        "\"\"",
        "é\u{10ffff}",
        "it\"s",
        " pad ",
        "\"crlf\r\nline\"",
        "\"\"\"\"",
        "",
    ],
];

const DAMAGE: [&str; 14] = [
    "\"",
    "\r",
    "\n",
    ",",
    "x",
    "\n\n",
    "\r\r\n",
    "\"open",
    "\"closed\"text,",
    "02134",
    "2023-02-29",
    " ",
    "\"\n",
    "\u{feff}",
];

fn table(numbers: &mut Xorshift, rows: usize, odd_cells: u64) -> Vec<u8> {
    let newline = numbers.pick(&["\n", "\r\n"]);
    let mut text = format!("a,b,c,d,e,f{newline}");
    for row in 0..rows {
        for (column, cells) in CELLS.iter().enumerate() {
            if column > 0 {
                text.push(',');
            }
            text.push_str(if numbers.below(100) < odd_cells {
                numbers.pick(cells)
            } else {
                cells[row % 3]
            });
        }
        text.push_str(newline);
    }
    if numbers.below(3) == 0 {
        text.truncate(text.len() - newline.len());
    }
    text.into_bytes()
}

fn assert_same(content: &[u8], has_header: bool, workers: usize, label: &str) {
    let [expected, actual] = both(&schema(), content, has_header, workers);
    assert_eq!(actual.refusal, expected.refusal, "{label}");
    assert_eq!(
        format!("{:?}", actual.table),
        format!("{:?}", expected.table),
        "{label}"
    );
    assert_eq!(actual.sizes, expected.sizes, "{label}");
}

#[test]
fn well_formed_tables_read_the_same_rows_in_the_same_batches() {
    for seed in 1..=60 {
        let mut numbers = Xorshift(seed * 0x9e37_79b9);
        let rows = numbers.pick(&[0, 1, 2, 63, 500, 8_191, 8_192, 8_193, 20_000]);
        let odd_cells = numbers.pick(&[0, 5, 100]);
        let content = table(&mut numbers, rows, odd_cells);
        let workers = numbers.pick(&[0, 1, 3]);
        assert_same(&content, true, workers, &format!("seed {seed}"));
    }
}

#[test]
fn blank_lines_and_other_line_ends_keep_the_rows_of_each_batch() {
    let row = "1,0.5,true,2024-01-01,2024-01-01T00:00:00,x";
    let long = format!(
        "1,0.5,true,2024-01-01,2024-01-01T00:00:00,{}",
        "x".repeat(3_000)
    );
    let rows = |row: &str, count: usize, end: &str| format!("{row}{end}").repeat(count);
    for content in [
        rows(row, 100, "\n\n") + &rows(row, 20_000, "\n"),
        rows(row, 20_000, "\n") + "\n\n",
        rows(row, 20_000, "\n") + "\n" + &rows(row, 20, "\n"),
        "\n".to_string() + &rows(row, 20_000, "\n"),
        rows(row, 20_000, "\r"),
        rows(row, 100, "\r"),
        rows(row, 20_000, "\r\n") + "\r\n" + &rows(row, 20_000, "\r\n"),
        rows(row, 9_000, "\n") + &rows(row, 9_000, "\r") + &rows(row, 9_000, "\r\n"),
        rows(&long, 6_000, "\r"),
        rows(&long, 6_000, "\n") + &long,
    ] {
        let start = &content[..60];
        assert_same(content.as_bytes(), false, 2, start);
        assert_same(format!("a,b,c,d,e,f\n{content}").as_bytes(), true, 2, start);
    }
}

#[test]
fn batches_cut_by_bytes_end_at_the_same_records() {
    let row = "1,0.5,true,2024-01-01,2024-01-01T00:00:00,";
    for end in ["\n", "\r\n"] {
        let filled = |start: &str, bytes: usize| {
            format!(
                "{start}{}{end}",
                "x".repeat(bytes - start.len() - end.len())
            )
        };
        let rows = filled(row, 8_192).repeat(2_100);
        for header in [8_190, 8_191, 8_192, 8_193, 8_194] {
            let content = filled("a,b,c,d,e,", header) + &rows;
            assert_same(content.as_bytes(), true, 2, &format!("{end:?} {header}"));
        }
        assert_same(rows.as_bytes(), false, 2, end);
    }
}

#[test]
fn a_wide_table_grows_its_batches_only_after_a_full_one() {
    let columns = 1_000;
    let fields = (0..columns).map(|at| Field::new(format!("c{at}"), DataType::Utf8, true));
    let schema = Arc::new(Schema::new(fields.collect::<Vec<_>>()));
    let row = |cell: &str| vec![cell; columns].join(",") + "\n";
    let content = row("header") + &row(&"x".repeat(100)).repeat(90) + &row("y").repeat(3_000);
    let [expected, actual] = both(&schema, content.as_bytes(), true, 2);
    assert_eq!(actual.sizes, expected.sizes);
    assert!(expected.sizes.windows(2).any(|pair| pair[0].0 < pair[1].0));
}

#[test]
fn damaged_tables_keep_the_rows_and_the_refusal_of_the_sequential_reader() {
    for seed in 1..=400 {
        let mut numbers = Xorshift(seed * 0x9e37_79b9);
        let rows = numbers.pick(&[1, 3, 40, 40, 40, 9_000]);
        let mut content = table(&mut numbers, rows, 20);
        for _ in 0..1 + numbers.below(2) {
            let at = numbers.below(content.len() as u64 + 1) as usize;
            let damage = numbers.pick(&DAMAGE).bytes();
            let removed = numbers.below(3) as usize;
            content.splice(at..content.len().min(at + removed), damage);
        }
        let has_header = numbers.below(2) == 0;
        assert_same(&content, has_header, 2, &format!("seed {seed}"));
    }
}

#[test]
fn refusals_name_the_line_of_the_sequential_reader() {
    let row = "1,0.5,true,2024-01-01,2024-01-01T00:00:00,x\n";
    for bad in [
        "1,0.5,true,2024-01-01,2024-01-01T00:00:00\n",
        "02134,0.5,true,2024-01-01,2024-01-01T00:00:00,x\n",
        "1,0.5,true,2023-02-29,2024-01-01T00:00:00,x\n",
        "1,0.5,yes,2024-01-01,2024-01-01T00:00:00,x\n",
        "1,0.5,true,2024-01-01,2024-01-01T00:00:00,\"x\n",
        "1,0.5,true,2024-01-01,2024-01-01T00:00:00,\"x\"y\n",
    ] {
        let content = format!("a,b,c,d,e,f\n{}{bad}{row}", row.repeat(20_000));
        let [expected, actual] = both(&schema(), content.as_bytes(), true, 3);
        let refusal = expected.refusal.unwrap();
        assert!(refusal.contains("line 2000"), "{refusal}");
        assert_eq!(actual.refusal, Some(refusal));
        assert_eq!(actual.table.num_rows(), expected.table.num_rows());
    }
}

#[test]
fn every_well_formed_cell_is_read_without_the_sequential_reader() {
    let kinds = schema();
    for (column, cells) in CELLS.iter().enumerate() {
        for cell in *cells {
            let record = (0..CELLS.len())
                .map(|at| if at == column { cell } else { "" })
                .collect::<Vec<_>>()
                .join(",");
            let batch = plain_batch(
                record.as_bytes(),
                b',',
                &kinds,
                &no_padding(),
                &mut Default::default(),
            );
            assert!(batch.is_some(), "{cell}");
        }
    }
}

struct Failing<'a>(&'a [u8]);

impl Read for Failing<'_> {
    fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
        if self.0.is_empty() {
            return Err(std::io::Error::other("damaged"));
        }
        self.0.read(buffer)
    }
}

fn cuts(input: impl Read, rows: usize, bytes: usize) -> Vec<Option<String>> {
    Cutter::new(input, b',', (rows, rows), Some(2), bytes)
        .map(|cut| match cut {
            Cut::Records((records, _)) => Some(String::from_utf8(records).unwrap()),
            Cut::Refused => None,
        })
        .collect()
}

#[test]
fn chunks_end_at_records_and_a_read_error_refuses() {
    let content = "h,i\n1,\"a\nb\"\n2,c\n3,d";
    let chunks = |rows, bytes| cuts(content.as_bytes(), rows, bytes);
    let text = |parts: &[&str]| {
        parts
            .iter()
            .map(|part| Some(part.to_string()))
            .collect::<Vec<_>>()
    };
    assert_eq!(chunks(2, 100), text(&["1,\"a\nb\"\n2,c\n", "3,d"]));
    assert_eq!(chunks(2, 1), text(&["1,\"a\nb\"\n", "2,c\n", "3,d"]));
    assert_eq!(chunks(9, 100), text(&["1,\"a\nb\"\n2,c\n3,d"]));
    for header in [
        "h\n",
        "h,i,j\n",
        "h,\"i\n",
        "h,\"i\"j\n",
        "h,i\r1,2\n",
        "h,i",
    ] {
        assert_eq!(cuts(header.as_bytes(), 9, 100), [None], "{header:?}");
    }
    assert_eq!(cuts(Failing(content.as_bytes()), 9, 100), [None]);
}
