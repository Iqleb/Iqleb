use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use arrow::array::{
    new_null_array, ArrayRef, BooleanArray, Date32Array, Date64Array, Decimal128Array,
    Decimal256Array, DurationNanosecondArray, Float32Array, Float64Array, Int64Array, RecordBatch,
    StringArray, Time64NanosecondArray, TimestampNanosecondArray, UInt64Array,
};
use arrow::csv::writer::Terminator;
use arrow::csv::WriterBuilder;
use arrow::datatypes::{i256, DataType, Field, IntervalUnit, Schema};

use super::super::batch::write_shared;
use super::{format_slices, text_bound, MAX_TEXT_BYTES, MIN_TEXT_BYTES};

const ROWS: usize = 8192;

fn cycle<T: Copy>(values: &[Option<T>]) -> impl Iterator<Item = Option<T>> + '_ {
    values.iter().copied().cycle().take(ROWS)
}

fn batch(columns: Vec<ArrayRef>) -> RecordBatch {
    let fields: Vec<Field> = columns
        .iter()
        .enumerate()
        .map(|(index, column)| {
            Field::new(
                format!("column \"{index}\""),
                column.data_type().clone(),
                true,
            )
        })
        .collect();
    RecordBatch::try_new(Arc::new(Schema::new(fields)), columns).unwrap()
}

fn fixed_width_columns() -> Vec<ArrayRef> {
    vec![
        Arc::new(Int64Array::from_iter(cycle(&[
            Some(i64::MIN),
            None,
            Some(7),
        ]))),
        Arc::new(UInt64Array::from_iter(cycle(&[Some(u64::MAX), None]))),
        Arc::new(Float64Array::from_iter(cycle(&[
            Some(f64::MIN),
            Some(-f64::MIN_POSITIVE),
            Some(-1.234_567_890_123_456_7e-300),
            Some(f64::NEG_INFINITY),
            Some(f64::NAN),
            None,
        ]))),
        Arc::new(Float32Array::from_iter(cycle(&[
            Some(f32::MIN),
            Some(-f32::MIN_POSITIVE),
            None,
        ]))),
        Arc::new(BooleanArray::from_iter(cycle(&[
            Some(false),
            Some(true),
            None,
        ]))),
        Arc::new(Date32Array::from_iter(cycle(&[
            Some(-3_000_000),
            Some(20_000),
            None,
        ]))),
        Arc::new(Date64Array::from_iter(cycle(&[
            Some(1_700_000_000_123),
            None,
        ]))),
        Arc::new(Time64NanosecondArray::from_iter(cycle(&[
            Some(86_399_999_999_999),
            None,
        ]))),
        Arc::new(TimestampNanosecondArray::from_iter(cycle(&[
            Some(i64::MIN + 1),
            Some(i64::MAX),
            None,
        ]))),
        Arc::new(
            TimestampNanosecondArray::from_iter(cycle(&[Some(i64::MIN + 1), None]))
                .with_timezone("+05:30"),
        ),
        Arc::new(DurationNanosecondArray::from_iter(cycle(&[
            Some(i64::MIN + 1),
            None,
        ]))),
        Arc::new(
            Decimal128Array::from_iter(cycle(&[Some(-(10_i128.pow(38) - 1)), None]))
                .with_precision_and_scale(38, 37)
                .unwrap(),
        ),
    ]
}

fn texts(values: &[Option<&str>]) -> ArrayRef {
    Arc::new(StringArray::from_iter(cycle(values)))
}

fn builder(header: bool, terminator: Terminator) -> WriterBuilder {
    WriterBuilder::new()
        .with_header(header)
        .with_line_terminator(terminator)
}

fn written(batch: &RecordBatch, jobs: usize, header: bool, quoted: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    write_shared(&mut out, batch, jobs, quoted, |first| {
        builder(header && first, Terminator::CRLF)
    })
    .unwrap();
    out
}

#[test]
fn shared_formatting_writes_the_bytes_of_one_thread() {
    let mut columns = fixed_width_columns();
    columns.push(texts(&[
        Some("plain"),
        Some(""),
        None,
        Some("a,b"),
        Some("say \"hi\""),
        Some("two\r\nlines"),
        Some("007"),
        Some("semi;colon|tab\t"),
        Some("\u{FDD0}\u{FDE0}\u{FDD0}"),
    ]));
    let whole = batch(columns);
    for source in [whole.clone(), whole.slice(5, 8000)] {
        for header in [true, false] {
            for quoted in [&b""[..], &b";|\t"[..]] {
                let expected = written(&source, 0, header, quoted);
                for jobs in 1..=4 {
                    assert!(format_slices(&source, jobs, |_, _| Some(Vec::new())).is_some());
                    assert!(
                        written(&source, jobs, header, quoted) == expected,
                        "{jobs} jobs, header {header}, quoted {quoted:?}"
                    );
                }
            }
        }
    }
}

#[test]
fn the_bound_covers_the_text_of_every_admitted_type() {
    for column in fixed_width_columns().into_iter().chain([texts(&[
        Some("\"\"\""),
        Some(","),
        Some(""),
        None,
    ])]) {
        let name = column.data_type().clone();
        let whole = batch(vec![column]);
        for source in (0..6).map(|row| whole.slice(row, 1)).chain([whole.clone()]) {
            let bound = text_bound(&source).unwrap();
            let text = written(&source, 0, true, b"").len();
            assert!(text <= bound, "{name}: {text} bytes, bound {bound}");
        }
    }
}

#[test]
fn the_bound_covers_a_column_name_of_quotes() {
    let field = Field::new("\"".repeat(500), DataType::Int64, true);
    let ids: ArrayRef = Arc::new(Int64Array::from_iter_values([1]));
    let source = RecordBatch::try_new(Arc::new(Schema::new(vec![field])), vec![ids]).unwrap();
    assert!(written(&source, 0, true, b"").len() <= text_bound(&source).unwrap());
}

#[test]
fn a_slice_is_bounded_by_its_own_text() {
    let long = "x".repeat(1000);
    let whole = batch(vec![texts(&[Some(long.as_str())])]);
    let part = text_bound(&whole.slice(100, 10)).unwrap();
    assert!((20_000..21_000).contains(&part), "{part}");
}

#[test]
fn slices_cover_every_row_once_and_only_the_first_gets_the_header() {
    let source = batch(fixed_width_columns());
    for jobs in 1..=4 {
        let parts = format_slices(&source, jobs, |slice, first| {
            Some(vec![u8::from(first); slice.num_rows()])
        })
        .unwrap();
        assert_eq!(parts.len(), jobs + 1);
        assert_eq!(parts.iter().map(Vec::len).sum::<usize>(), ROWS);
        for (index, part) in parts.iter().enumerate() {
            assert!(part.iter().all(|&first| (first == 1) == (index == 0)));
        }
    }
}

#[test]
fn small_large_and_unbounded_batches_are_not_sliced() {
    let sliced = |source: &RecordBatch, jobs| {
        let calls = AtomicUsize::new(0);
        let parts = format_slices(source, jobs, |_, _| {
            calls.fetch_add(1, Ordering::SeqCst);
            Some(Vec::new())
        });
        assert_eq!(parts.is_none(), calls.into_inner() == 0);
        parts.is_some()
    };
    let source = batch(fixed_width_columns());
    assert!(sliced(&source, 2));
    assert!(!sliced(&source, 0));
    assert!(!sliced(&source.slice(0, 0), 2));
    let long_name = Schema::new(vec![Field::new(
        "x".repeat(MIN_TEXT_BYTES),
        DataType::Int64,
        true,
    )]);
    assert!(!sliced(&RecordBatch::new_empty(Arc::new(long_name)), 2));
    let small = source.slice(0, 1000);
    assert!(text_bound(&small).unwrap() < MIN_TEXT_BYTES);
    assert!(!sliced(&small, 2));
    let long = "x".repeat(MAX_TEXT_BYTES / 2 / ROWS + 1);
    let large = batch(vec![texts(&[Some(long.as_str())])]);
    assert!(text_bound(&large).unwrap() > MAX_TEXT_BYTES);
    assert!(!sliced(&large, 2));
    for data_type in [
        DataType::Interval(IntervalUnit::MonthDayNano),
        DataType::Decimal256(76, 0),
        DataType::LargeUtf8,
    ] {
        let mut columns = fixed_width_columns();
        columns.push(new_null_array(&data_type, ROWS));
        assert!(!sliced(&batch(columns), 2), "{data_type}");
    }
    let wide: ArrayRef = Arc::new(Decimal256Array::from_iter(cycle(&[Some(i256::MAX)])));
    assert_eq!(text_bound(&batch(vec![wide])), None);
}

#[test]
fn a_failed_or_panicking_worker_gives_the_batch_back() {
    let source = batch(fixed_width_columns());
    assert_eq!(
        format_slices(&source, 2, |_, first| first.then(Vec::new)),
        None
    );
    assert_eq!(
        format_slices(&source, 2, |_, first| (!first).then(Vec::new)),
        None
    );
    assert_eq!(
        format_slices(&source, 2, |_, first| {
            assert!(first, "injected worker panic");
            Some(Vec::new())
        }),
        None
    );
}

#[test]
fn a_value_that_cannot_be_written_gives_the_error_and_text_of_one_thread() {
    let times = (0..ROWS).map(|row| if row == 8000 { i64::MAX } else { 0 });
    let mut columns = fixed_width_columns();
    columns.push(Arc::new(Time64NanosecondArray::from_iter_values(times)));
    let source = batch(columns);
    let failed = |jobs| {
        let mut out = Vec::new();
        let error = write_shared(&mut out, &source, jobs, b"", |first| {
            builder(first, Terminator::CRLF)
        })
        .unwrap_err();
        (error.to_string(), out)
    };
    let expected = failed(0);
    assert!(expected.0.contains("8001"), "{}", expected.0);
    assert!(failed(3) == expected);
}
