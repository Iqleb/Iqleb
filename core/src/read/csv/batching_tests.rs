use arrow::array::{Array, RecordBatch, StringArray};
use arrow::csv::ReaderBuilder;

use super::super::text_parallel;

use super::reader::{ByteBoundedReader, BATCH_BYTES};
use super::test_support::{first_column, string_schema};

fn batched(input: &str, columns: usize, header: bool, bound: usize) -> Vec<Vec<Vec<String>>> {
    let schema = string_schema(columns);
    ByteBoundedReader::new(
        {
            let schema = schema.clone();
            move |rows, first| {
                ReaderBuilder::new(schema.clone())
                    .with_header(header && first)
                    .with_batch_size(rows)
                    .build_decoder()
            }
        },
        &schema,
        input.as_bytes(),
        bound,
    )
    .map(|batch| {
        let batch = batch.unwrap();
        (0..batch.num_rows())
            .map(|row| {
                (0..columns)
                    .map(|col| {
                        let cells = batch
                            .column(col)
                            .as_any()
                            .downcast_ref::<StringArray>()
                            .unwrap();
                        cells.value(row).to_string()
                    })
                    .collect()
            })
            .collect()
    })
    .collect()
}

fn flat(batches: Vec<Vec<Vec<String>>>) -> Vec<Vec<String>> {
    batches.into_iter().flatten().collect()
}

#[test]
fn batches_flush_once_accumulated_bytes_reach_the_bound() {
    let input: String = (0..100).map(|i| format!("{i:04},abcdef\n")).collect();
    let unbounded = batched(&input, 2, false, usize::MAX);
    assert_eq!(unbounded.len(), 1);
    let bounded = batched(&input, 2, false, 100);
    assert!(bounded.len() > 5, "{} batches", bounded.len());
    assert!(bounded.iter().all(|batch| !batch.is_empty()));
    assert_eq!(flat(bounded), flat(unbounded));
}

#[test]
fn a_row_larger_than_the_bound_is_read_whole_in_its_own_batch() {
    let long = "x".repeat(5_000);
    let input = format!("a,b\n1,{long}\n2,y\n");
    let batches = batched(&input, 2, true, 64);
    assert_eq!(batches.len(), 2);
    assert_eq!(batches[0], [["1".to_string(), long]]);
    assert_eq!(batches[1], [["2".to_string(), "y".to_string()]]);
}

#[test]
fn a_row_ending_exactly_at_the_bound_is_followed_by_one_more_row() {
    let input = "aaaa,bbb\ncccc,ddd\neeee,fff\n";
    let batches = batched(input, 2, false, 9);
    assert_eq!(batches.iter().map(Vec::len).collect::<Vec<_>>(), [2, 1]);
}

#[test]
fn quoted_newlines_straddling_the_bound_never_split_a_record() {
    let input = "k,v\n1,\"line one\nline two\r\nline three\"\n2,\"a\rb\"\n3,plain\n";
    let expected = flat(batched(input, 2, true, usize::MAX));
    assert_eq!(expected.len(), 3);
    assert_eq!(expected[0][1], "line one\nline two\r\nline three");
    for bound in 1..=input.len() {
        assert_eq!(flat(batched(input, 2, true, bound)), expected, "{bound}");
    }
}

#[test]
fn every_line_ending_and_a_missing_final_newline_survive_any_bound() {
    for input in [
        "1,a\r\n2,b\r\n3,c",
        "1,a\r2,b\r3,c\r",
        "1,a\n\n2,b\n3,\"c\"",
        "1,\"a\"\"q\"\"\nz\"\r\n2,b\n",
    ] {
        let expected = flat(batched(input, 2, false, usize::MAX));
        for bound in 1..=input.len() + 1 {
            assert_eq!(
                flat(batched(input, 2, false, bound)),
                expected,
                "{input:?} {bound}"
            );
        }
    }
}

#[test]
fn a_sequential_reader_keeps_a_bom_that_starts_a_record_in_every_batch() {
    let columns = 10_000;
    let schema = string_schema(columns);
    assert!(
        text_parallel::sequential_batch_rows(&schema) > text_parallel::decode_batch_rows(&schema)
    );
    let record = format!("\u{feff}{}v\n", "v,".repeat(columns - 1));
    let content = record.repeat(400);
    let reader = ByteBoundedReader::new(
        {
            let schema = schema.clone();
            move |rows, _| {
                ReaderBuilder::new(schema.clone())
                    .with_header(false)
                    .with_batch_size(rows)
                    .build_decoder()
            }
        },
        &schema,
        content.as_bytes(),
        BATCH_BYTES,
    );
    let batches: Vec<RecordBatch> = reader.map(Result::unwrap).collect();
    assert!(batches.len() > 2);
    let cells = first_column(batches);
    assert_eq!(cells.len(), 400);
    assert!(cells.iter().all(|cell| cell == "\u{feff}v"));
}
