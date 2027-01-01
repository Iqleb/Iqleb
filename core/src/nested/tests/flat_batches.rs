use super::support::rendered_directly;
use super::*;
use crate::convert::admission::{bounded, MAX_BATCH_BYTES};
use crate::nested::flatten::flatten_source;
use crate::read::BatchSource;
use arrow::array::{DictionaryArray, Int32Array};

const CELL_TEXT_BYTES: usize = 1 << 20;
const HELD_BOUND_BYTES: usize = MAX_BATCH_BYTES + 4 * CELL_TEXT_BYTES;

fn flat_writer_family(rows: usize) -> RecordBatch {
    let text = |letter: &str| -> ArrayRef {
        Arc::new(DictionaryArray::new(
            Int32Array::from(vec![0; rows]),
            Arc::new(StringArray::from(vec![letter.repeat(CELL_TEXT_BYTES)])),
        ))
    };
    let columns = [
        one_member(text("a")),
        Arc::new(Int64Array::from_iter_values(0..rows as i64)) as ArrayRef,
        one_member(text("b")),
    ];
    RecordBatch::try_from_iter(["first", "index", "second"].into_iter().zip(columns)).unwrap()
}

fn flattened(input: RecordBatch) -> impl Iterator<Item = RecordBatch> {
    let source = BatchSource {
        schema: input.schema(),
        total_rows: Some(input.num_rows() as u64),
        bytes_read: None,
        batches: Box::new(std::iter::once(Ok(input))),
        note: None,
        metadata_stats: None,
    };
    let (flat, _) = flatten_source(source, Path::new("input.parquet"));
    flat.batches.map(Result::unwrap)
}

fn text_bytes(batch: &RecordBatch) -> usize {
    batch
        .columns()
        .iter()
        .filter_map(|column| column.as_string_opt::<i32>())
        .map(|column| column.value_data().len())
        .sum()
}

fn most_text_held(rows: usize) -> usize {
    let input = flat_writer_family(rows);
    let expected: Vec<String> = [0, 2]
        .iter()
        .map(|&column| rendered_directly(&input.column(column).slice(0, 1), 0))
        .collect();
    let mut seen = 0;
    let mut most = 0;
    for batch in flattened(input) {
        most = most.max(text_bytes(&batch));
        let index = batch
            .column(1)
            .as_primitive::<arrow::datatypes::Int64Type>();
        for row in 0..batch.num_rows() {
            assert_eq!(index.value(row), seen);
            assert_eq!(batch.column(0).as_string::<i32>().value(row), expected[0]);
            assert_eq!(batch.column(2).as_string::<i32>().value(row), expected[1]);
            seen += 1;
        }
    }
    assert_eq!(seen, rows as i64);
    most
}

#[test]
fn flattened_text_held_at_once_does_not_grow_with_the_input() {
    let small = most_text_held(40);
    let large = most_text_held(160);
    assert!(small <= HELD_BOUND_BYTES, "{small}");
    assert!(large <= HELD_BOUND_BYTES, "{large}");
}

#[test]
fn a_batch_with_no_rows_stays_one_empty_batch() {
    let rows: Vec<usize> = flattened(flat_writer_family(0))
        .map(|batch| batch.num_rows())
        .collect();
    assert_eq!(rows, [0]);
}

#[test]
fn a_batch_whose_text_is_under_the_batch_limit_stays_whole() {
    let rows: Vec<usize> = flattened(flat_writer_family(24))
        .map(|batch| batch.num_rows())
        .collect();
    assert_eq!(rows, [24]);
}

#[test]
fn a_split_batch_with_a_large_plain_column_passes_admission() {
    let family = flat_writer_family(33);
    let plain: ArrayRef = Arc::new(StringArray::from_iter_values(
        (0..33).map(|_| "p".repeat(2 * CELL_TEXT_BYTES + CELL_TEXT_BYTES / 2)),
    ));
    let input = RecordBatch::try_from_iter([
        ("first", family.column(0).clone()),
        ("plain", plain),
        ("second", family.column(2).clone()),
    ])
    .unwrap();
    let batches = flattened(input).map(Ok);
    let rows: usize = bounded(Path::new("input.parquet"), batches)
        .map(|batch| batch.unwrap().num_rows())
        .sum();
    assert_eq!(rows, 33);
}
