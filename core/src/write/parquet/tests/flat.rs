use super::*;
use crate::test_support::Xorshift;
use crate::write::parquet::encoding::{EncodedColumn, GroupEncoder, RowGroupJob};
use crate::write::parquet::flat::{encodes_all, FlatEncoder};
use arrow::array::{ArrayRef, BooleanArray, Date32Array, Int64Array, TimestampMicrosecondArray};
use arrow::datatypes::TimeUnit;

fn schema_of(types: &[DataType]) -> SchemaRef {
    Arc::new(Schema::new(
        types
            .iter()
            .enumerate()
            .map(|(at, kind)| Field::new(format!("c{at}"), kind.clone(), true))
            .collect::<Vec<_>>(),
    ))
}

fn flat_types() -> Vec<DataType> {
    vec![
        DataType::Int64,
        DataType::Float64,
        DataType::Date32,
        DataType::Timestamp(TimeUnit::Microsecond, None),
        DataType::Boolean,
        DataType::Utf8,
    ]
}

struct Shape {
    distinct: u64,
    null_percent: u64,
    longest_run: u64,
    rising: bool,
    prefix: &'static str,
    padding: usize,
}

const MEADOW: Shape = Shape {
    distinct: 1 << 40,
    null_percent: 5,
    longest_run: 2,
    rising: false,
    prefix: "amber meadow ",
    padding: 6,
};

impl Shape {
    fn text(&self, value: u64) -> String {
        let number = if value.is_multiple_of(7) {
            String::new()
        } else {
            value.to_string()
        };
        let padding = "xyzé".repeat(if value.is_multiple_of(5) {
            0
        } else {
            self.padding
        });
        let prefix = self.prefix;
        if value.is_multiple_of(2) {
            format!("{prefix}{number}{padding}")
        } else {
            format!("{prefix}{padding}{number}")
        }
    }

    fn batch(&self, schema: &SchemaRef, rows: usize, numbers: &mut Xorshift) -> RecordBatch {
        let mut cells = Vec::new();
        let mut value = 0;
        while cells.len() < rows {
            value = if self.rising {
                value + 1 + numbers.below(3)
            } else {
                numbers.below(self.distinct)
            };
            let cell = (numbers.below(100) >= self.null_percent).then_some(value);
            let run = 1 + numbers.below(self.longest_run) as usize;
            cells.extend(std::iter::repeat_n(cell, run.min(rows - cells.len())));
        }
        let float = |value: u64| match value {
            1 => -0.0,
            2 => 0.0,
            _ => value as f64 / 8.0 - 1.0,
        };
        let columns = schema
            .fields()
            .iter()
            .map(|field| -> ArrayRef {
                let cells = cells.iter().copied();
                match field.data_type() {
                    DataType::Int64 => Arc::new(Int64Array::from_iter(
                        cells.map(|cell| cell.map(|value| value as i64 - 3)),
                    )),
                    DataType::Float64 => {
                        Arc::new(Float64Array::from_iter(cells.map(|cell| cell.map(float))))
                    }
                    DataType::Date32 => Arc::new(Date32Array::from_iter(
                        cells.map(|cell| cell.map(|value| value as i32)),
                    )),
                    DataType::Boolean => Arc::new(BooleanArray::from_iter(
                        cells.map(|cell| cell.map(|value| value % 2 == 1)),
                    )),
                    DataType::Utf8 => Arc::new(StringArray::from_iter(
                        cells.map(|cell| cell.map(|value| self.text(value))),
                    )),
                    _ => Arc::new(TimestampMicrosecondArray::from_iter(
                        cells.map(|cell| cell.map(|value| -(value as i64) * 7)),
                    )),
                }
            })
            .collect();
        RecordBatch::try_new(schema.clone(), columns).unwrap()
    }
}

fn assert_same_file(
    schema: &SchemaRef,
    batches: &[RecordBatch],
    codec: Codec,
    group_rows: usize,
    label: &str,
) {
    let dir = tempfile::tempdir().unwrap();
    let expected = dir.path().join("crate.parquet");
    write_serial(&expected, schema, batches, codec, group_rows);
    let expected = std::fs::read(expected).unwrap();
    for jobs in [0, 2] {
        let path = dir.path().join(format!("{jobs}.parquet"));
        write_jobs(
            &path,
            batches.to_vec(),
            schema.clone(),
            codec,
            group_rows,
            jobs,
        );
        assert!(
            std::fs::read(path).unwrap() == expected,
            "{label}, {jobs} jobs"
        );
    }
}

#[test]
fn flat_tables_have_the_bytes_the_parquet_crate_writes() {
    let schema = schema_of(&flat_types());
    for seed in 1..=120 {
        let mut numbers = Xorshift(seed * 0x9e37_79b9);
        let shape = Shape {
            distinct: numbers.pick(&[1, 2, 3, 8, 9, 200, 5_000, 1 << 40]),
            null_percent: numbers.pick(&[0, 0, 1, 20, 50, 99, 100]),
            longest_run: numbers.pick(&[1, 1, 3, 9, 40, 3_000]),
            rising: numbers.below(4) == 0,
            prefix: numbers.pick(&["", "ab", "amber mead", "é", "\u{10ffff}"]),
            padding: numbers.pick(&[0, 0, 1, 3, 4, 20, 90]),
        };
        let batches = (0..1 + numbers.below(5))
            .map(|_| {
                let rows = numbers.pick(&[1, 777, 1_024, 8_192]);
                let batch = shape.batch(&schema, rows, &mut numbers);
                let from = numbers.below(rows as u64 / 2 + 1) as usize;
                batch.slice(from, rows - from)
            })
            .collect::<Vec<_>>();
        let codec = numbers.pick(&[Codec::Snappy, Codec::Zstd { level: 3 }, Codec::None]);
        let group_rows = numbers.pick(&[5_000, 122_880]);
        assert_same_file(
            &schema,
            &batches,
            codec,
            group_rows,
            &format!("seed {seed}"),
        );
    }
}

#[test]
fn texts_that_outgrow_the_dictionary_have_the_bytes_the_parquet_crate_writes() {
    let schema = schema_of(&[DataType::Utf8]);
    for (padding, null_percent) in [(1, 0), (4, 10), (300, 0), (300, 40), (300_000, 0)] {
        let mut numbers = Xorshift(7);
        let shape = Shape {
            distinct: 1 << 40,
            null_percent,
            longest_run: 2,
            rising: false,
            prefix: "amber meadow ",
            padding,
        };
        let rows = (2_000_000 / (padding * 5 + 100)).min(8_192);
        let batches = (0..12)
            .map(|_| shape.batch(&schema, rows, &mut numbers))
            .collect::<Vec<_>>();
        let label = format!("padding {padding}, {null_percent} percent null");
        assert_same_file(&schema, &batches, Codec::Snappy, 122_880, &label);
    }
}

#[test]
fn tables_over_sixteen_columns_have_the_bytes_the_parquet_crate_writes() {
    let schema = schema_of(&[flat_types(), flat_types(), flat_types()].concat());
    let mut numbers = Xorshift(11);
    let batches = (0..7)
        .map(|_| MEADOW.batch(&schema, 8_192, &mut numbers))
        .collect::<Vec<_>>();
    assert_same_file(&schema, &batches, Codec::Snappy, 122_880, "wide");
}

#[test]
fn columns_outside_the_flat_encoder_keep_the_bytes_of_the_parquet_crate() {
    let nan: ArrayRef = Arc::new(Float64Array::from(vec![Some(1.0), Some(f64::NAN), None]));
    let gaps: ArrayRef = Arc::new(StringArray::from(vec![Some("a"), None, Some("")]));
    let repeated = |array: &ArrayRef| {
        let parts = (0..3_000).map(|_| array.as_ref()).collect::<Vec<_>>();
        arrow::compute::concat(&parts).unwrap()
    };
    let schema = schema_of(&[DataType::Float64, DataType::Int64, DataType::Utf8]);
    let batches = (0..20)
        .map(|at| {
            let unique = Int64Array::from_iter_values(at * 9_000..(at + 1) * 9_000);
            let columns = vec![repeated(&nan), Arc::new(unique) as _, repeated(&gaps)];
            RecordBatch::try_new(schema.clone(), columns).unwrap()
        })
        .collect::<Vec<_>>();
    assert_same_file(&schema, &batches, Codec::Snappy, 250_000, "declined");

    let columns = ArrowSchemaConverter::new().convert(&schema).unwrap();
    let snappy = parquet::basic::Compression::SNAPPY;
    let mut encoder = FlatEncoder::new(snappy, 3, false).unwrap();
    let encodes = [0, 1, 2].map(|at| {
        let arrays = batches.iter().map(|batch| batch.column(at).clone());
        let arrays = arrays.collect::<Vec<_>>();
        encoder.encode(&columns.column(at), &arrays, at).is_some()
    });
    assert_eq!(encodes, [false, false, true]);
}

#[test]
fn one_thread_can_finish_several_row_groups_before_the_first_is_written() {
    let schema = schema_of(&[DataType::Utf8]);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("groups.parquet");
    let writer = serialized_writer(&path, &schema, Codec::None, 122_880);
    let cells = (0..200_u64).map(|at| Some(format!("{at:01000}")));
    let batch = RecordBatch::try_new(
        schema.clone(),
        vec![Arc::new(StringArray::from_iter(cells))],
    )
    .unwrap();
    let budgets = [(); 3].map(|()| pages::PageBudget::new(300_000));
    let mut encoder = GroupEncoder::new(
        &writer,
        schema,
        FlatEncoder::new(parquet::basic::Compression::UNCOMPRESSED, 1, false),
        &budgets,
        pages::MetadataBudget::new(METADATA_BYTES),
    );
    let groups = [0, 1, 2].map(|index| {
        let job = RowGroupJob::new(index, vec![batch.clone()], ENCODER_WORK_BYTES);
        encoder.encode(&job).unwrap().unwrap()
    });
    assert!(groups
        .iter()
        .flatten()
        .all(|column| matches!(column, EncodedColumn::Flat(..))));
}

#[test]
fn a_refusal_of_one_thread_is_the_refusal_of_the_conversion() {
    let schema = schema_of(&flat_types());
    let mut numbers = Xorshift(5);
    let batch = MEADOW.batch(&schema, 64, &mut numbers);
    for _ in 0..40 {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("refused.parquet");
        let source = source_of(
            schema.clone(),
            std::iter::repeat_n(batch.clone(), 200).map(Ok),
        );
        let error =
            write_with_metadata(source, &path, Codec::Snappy, 64, 4, 128 * 1024).unwrap_err();
        assert_eq!(error.kind(), "needs-memory", "{error}");
    }
}

#[test]
fn a_table_without_columns_is_left_to_the_parquet_crate() {
    assert!(!encodes_all(&Schema::empty()));
}
