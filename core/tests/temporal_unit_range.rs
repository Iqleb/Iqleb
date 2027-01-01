use crate::common::options::options_for;
use apache_avro::types::Value;
use apache_avro::{Codec, Schema, Writer};
use arrow::array::{
    Array, ArrayRef, AsArray, Date32Array, Date64Array, RecordBatch, TimestampMicrosecondArray,
    TimestampMillisecondArray, TimestampSecondArray,
};
use arrow::buffer::{NullBuffer, ScalarBuffer};
use arrow::datatypes::{
    DataType, Date32Type, Field, Schema as ArrowSchema, TimeUnit, TimestampMicrosecondType,
};
use arrow::ipc::reader::FileReader;
use arrow::ipc::writer::FileWriter;
use iqleb_core::{convert, IqlebError, OutputFormat};
use parquet::arrow::arrow_reader::ParquetRecordBatchReaderBuilder;
use parquet::arrow::ArrowWriter;
use std::path::{Path, PathBuf};
use std::sync::Arc;

const MILLIS_PER_DAY: i64 = 86_400_000;
const FORBIDDEN: [&str; 4] = [
    "Arithmetic overflow",
    "Cast error",
    "Json error",
    "overflows",
];

#[derive(Clone, Copy)]
enum Container {
    Arrow,
    Parquet,
}

#[derive(Clone, Copy)]
enum Unit {
    Second,
    Millisecond,
    Microsecond,
    Date32,
    Date64,
}

impl Unit {
    fn label(self) -> &'static str {
        match self {
            Unit::Second => "Timestamp(Second)",
            Unit::Millisecond => "Timestamp(Millisecond)",
            Unit::Microsecond => "Timestamp(Microsecond)",
            Unit::Date32 => "Date32",
            Unit::Date64 => "Date64",
        }
    }

    fn factor(self) -> i64 {
        match self {
            Unit::Second => 1_000_000,
            Unit::Millisecond => 1_000,
            _ => 1,
        }
    }

    fn array(self, zoned: bool, values: &[Option<i64>]) -> ArrayRef {
        let zone = zoned.then_some("UTC");
        match self {
            Unit::Second => {
                Arc::new(TimestampSecondArray::from(values.to_vec()).with_timezone_opt(zone))
            }
            Unit::Millisecond => {
                Arc::new(TimestampMillisecondArray::from(values.to_vec()).with_timezone_opt(zone))
            }
            Unit::Microsecond => {
                Arc::new(TimestampMicrosecondArray::from(values.to_vec()).with_timezone_opt(zone))
            }
            Unit::Date32 => Arc::new(Date32Array::from(
                values
                    .iter()
                    .map(|value| value.map(|v| i32::try_from(v).unwrap()))
                    .collect::<Vec<_>>(),
            )),
            Unit::Date64 => Arc::new(Date64Array::from(values.to_vec())),
        }
    }
}

fn write_binary(dir: &Path, container: Container, array: ArrayRef) -> PathBuf {
    let schema = Arc::new(ArrowSchema::new(vec![Field::new(
        "v",
        array.data_type().clone(),
        true,
    )]));
    let batch = RecordBatch::try_new(schema.clone(), vec![array]).unwrap();
    match container {
        Container::Arrow => {
            let path = dir.join("input.arrow");
            let mut writer =
                FileWriter::try_new(std::fs::File::create(&path).unwrap(), &schema).unwrap();
            writer.write(&batch).unwrap();
            writer.finish().unwrap();
            path
        }
        Container::Parquet => {
            let path = dir.join("input.parquet");
            let mut writer =
                ArrowWriter::try_new(std::fs::File::create(&path).unwrap(), schema, None).unwrap();
            writer.write(&batch).unwrap();
            writer.close().unwrap();
            path
        }
    }
}

fn avro_timestamps(dir: &Path, local: bool, values: &[Option<i64>]) -> PathBuf {
    let logical = if local {
        "local-timestamp-millis"
    } else {
        "timestamp-millis"
    };
    let schema = Schema::parse_str(&format!(
        r#"{{"type":"record","name":"R","fields":[{{"name":"v","type":["null",{{"type":"long","logicalType":"{logical}"}}]}}]}}"#
    ))
    .unwrap();
    let path = dir.join("input.avro");
    let mut writer =
        Writer::with_codec(&schema, std::fs::File::create(&path).unwrap(), Codec::Null).unwrap();
    for value in values {
        let cell = match (value, local) {
            (None, _) => Value::Union(0, Box::new(Value::Null)),
            (Some(v), false) => Value::Union(1, Box::new(Value::TimestampMillis(*v))),
            (Some(v), true) => Value::Union(1, Box::new(Value::LocalTimestampMillis(*v))),
        };
        writer
            .append_value(Value::Record(vec![("v".to_string(), cell)]))
            .unwrap();
    }
    writer.flush().unwrap();
    path
}

fn convert_as(input: &Path, to: OutputFormat) -> Result<PathBuf, IqlebError> {
    let output = input.with_extension(to.extension());
    let options = options_for(to);
    convert(input, &output, &options, |_| {}).map(|_| output)
}

fn assert_refused(input: &Path, to: OutputFormat, datatype: &str, value: i64) {
    let error = convert_as(input, to).unwrap_err();
    let text = error.to_string();
    for forbidden in FORBIDDEN {
        assert!(!text.contains(forbidden), "{datatype} {value}: {text}");
    }
    let name = input.file_name().unwrap().to_string_lossy();
    assert_eq!(
        text,
        format!(
            "Non-null {datatype} value {value} in column 'v' of '{}' is outside Iqleb's supported calendar range and cannot be represented without changing it to null or blank.",
            input.display()
        ),
        "{name}"
    );
    assert!(matches!(error, IqlebError::TemporalOutOfRange { .. }));
}

fn read_batches(path: &Path, container: Container) -> Vec<RecordBatch> {
    let file = std::fs::File::open(path).unwrap();
    match container {
        Container::Arrow => FileReader::try_new(file, None)
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap(),
        Container::Parquet => ParquetRecordBatchReaderBuilder::try_new(file)
            .unwrap()
            .build()
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap(),
    }
}

fn output_micros(path: &Path, container: Container) -> Vec<Option<i64>> {
    let mut out = Vec::new();
    for batch in &read_batches(path, container) {
        let column = batch.column(0);
        assert_eq!(
            column.data_type(),
            &DataType::Timestamp(TimeUnit::Microsecond, None)
        );
        out.extend(column.as_primitive::<TimestampMicrosecondType>().iter());
    }
    out
}

fn the_other(container: Container) -> (OutputFormat, Container) {
    match container {
        Container::Arrow => (OutputFormat::Parquet, Container::Parquet),
        Container::Parquet => (OutputFormat::Arrow, Container::Arrow),
    }
}

const CONTAINERS: [Container; 2] = [Container::Arrow, Container::Parquet];
const OVERFLOWING: [Unit; 2] = [Unit::Second, Unit::Millisecond];

#[test]
fn second_and_millisecond_timestamps_beyond_the_i64_microsecond_range_are_refused_by_type() {
    for container in CONTAINERS {
        for unit in OVERFLOWING {
            for zoned in [false, true] {
                let limit = i64::MAX / unit.factor();
                for value in [i64::MAX, i64::MIN, limit + 1, -limit - 1] {
                    for values in [
                        vec![Some(value)],
                        vec![None, Some(value), None],
                        vec![Some(0), None, Some(value)],
                    ] {
                        let dir = tempfile::tempdir().unwrap();
                        let input = write_binary(dir.path(), container, unit.array(zoned, &values));
                        for to in [
                            OutputFormat::Csv,
                            the_other(container).0,
                            OutputFormat::Jsonl,
                        ] {
                            assert_refused(&input, to, unit.label(), value);
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn the_largest_and_smallest_convertible_second_and_millisecond_values_still_convert() {
    for container in CONTAINERS {
        for unit in OVERFLOWING {
            for zoned in [false, true] {
                let limit = i64::MAX / unit.factor();
                let values = [Some(limit), None, Some(-limit), Some(0), None];
                let dir = tempfile::tempdir().unwrap();
                let input = write_binary(dir.path(), container, unit.array(zoned, &values));
                let (to, back) = the_other(container);
                let output = convert_as(&input, to).unwrap();
                let expected: Vec<Option<i64>> = values
                    .iter()
                    .map(|value| value.map(|v| v * unit.factor()))
                    .collect();
                assert_eq!(output_micros(&output, back), expected);
            }
        }
    }
}

#[test]
fn in_range_second_millisecond_and_microsecond_timestamps_render_as_before() {
    let last = 253_402_300_799_i64;
    let first = -62_135_596_800_i64;
    for container in CONTAINERS {
        for unit in [Unit::Second, Unit::Millisecond, Unit::Microsecond] {
            for zoned in [false, true] {
                let per_second = match unit {
                    Unit::Second => 1,
                    Unit::Millisecond => 1_000,
                    _ => 1_000_000,
                };
                let values = [Some(last * per_second), None, Some(first * per_second)];
                let dir = tempfile::tempdir().unwrap();
                let input = write_binary(dir.path(), container, unit.array(zoned, &values));
                let csv = convert_as(&input, OutputFormat::Csv).unwrap();
                let text = std::fs::read_to_string(csv).unwrap();
                assert_eq!(
                    text.lines().collect::<Vec<_>>(),
                    ["v", "9999-12-31T23:59:59", "\"\"", "0001-01-01T00:00:00"],
                    "{} zoned={zoned}",
                    unit.label()
                );
            }
        }
    }
}

#[test]
fn microsecond_and_date32_extremes_keep_the_calendar_range_refusal() {
    for container in CONTAINERS {
        for zoned in [false, true] {
            for value in [
                i64::MAX,
                i64::MIN,
                253_402_300_800_000_000,
                -62_135_596_800_000_001,
            ] {
                let dir = tempfile::tempdir().unwrap();
                let input = write_binary(
                    dir.path(),
                    container,
                    Unit::Microsecond.array(zoned, &[None, Some(value), None]),
                );
                assert_refused(&input, OutputFormat::Csv, "Timestamp(Microsecond)", value);
            }
        }
        for value in [i64::from(i32::MAX), i64::from(i32::MIN)] {
            let dir = tempfile::tempdir().unwrap();
            let input = write_binary(
                dir.path(),
                container,
                Unit::Date32.array(false, &[None, Some(value)]),
            );
            assert_refused(&input, OutputFormat::Csv, "Date32", value);
        }
    }
}

#[test]
fn a_date32_at_the_edge_of_the_text_range_converts_and_one_day_beyond_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_binary(
        dir.path(),
        Container::Arrow,
        Unit::Date32.array(false, &[Some(2_932_896), None, Some(-719_162)]),
    );
    let text = std::fs::read_to_string(convert_as(&input, OutputFormat::Csv).unwrap()).unwrap();
    assert_eq!(
        text.lines().collect::<Vec<_>>(),
        ["v", "9999-12-31", "\"\"", "0001-01-01"]
    );
    for value in [2_932_897_i64, -719_163] {
        let dir = tempfile::tempdir().unwrap();
        let input = write_binary(
            dir.path(),
            Container::Arrow,
            Unit::Date32.array(false, &[None, Some(value)]),
        );
        assert_refused(&input, OutputFormat::Csv, "Date32", value);
    }
}

#[test]
fn a_date64_beyond_the_date32_range_is_refused_by_type_and_the_boundary_converts() {
    let max = i64::from(i32::MAX) * MILLIS_PER_DAY + (MILLIS_PER_DAY - 1);
    let min = i64::from(i32::MIN) * MILLIS_PER_DAY;
    for value in [i64::MAX, i64::MIN, max + 1, min - 1] {
        for values in [
            vec![Some(value)],
            vec![None, Some(value), None],
            vec![Some(0), None, Some(value)],
        ] {
            let dir = tempfile::tempdir().unwrap();
            let input = write_binary(
                dir.path(),
                Container::Arrow,
                Unit::Date64.array(false, &values),
            );
            for to in [
                OutputFormat::Csv,
                OutputFormat::Parquet,
                OutputFormat::Jsonl,
            ] {
                assert_refused(&input, to, "Date64", value);
            }
        }
    }
    let dir = tempfile::tempdir().unwrap();
    let input = write_binary(
        dir.path(),
        Container::Arrow,
        Unit::Date64.array(false, &[Some(max), None, Some(min), Some(0)]),
    );
    let output = convert_as(&input, OutputFormat::Parquet).unwrap();
    let batches = read_batches(&output, Container::Parquet);
    let days: Vec<Option<i32>> = batches[0]
        .column(0)
        .as_primitive::<Date32Type>()
        .iter()
        .collect();
    assert_eq!(days, [Some(i32::MAX), None, Some(i32::MIN), Some(0)]);
}

#[test]
fn an_in_range_date64_still_renders_as_a_date() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_binary(
        dir.path(),
        Container::Arrow,
        Unit::Date64.array(false, &[Some(0), None, Some(1_700_000_000_000)]),
    );
    let text = std::fs::read_to_string(convert_as(&input, OutputFormat::Csv).unwrap()).unwrap();
    assert_eq!(
        text.lines().collect::<Vec<_>>(),
        ["v", "1970-01-01", "\"\"", "2023-11-14"]
    );
}

#[test]
fn avro_millisecond_timestamps_beyond_the_range_are_refused_by_logical_type() {
    for (local, label) in [
        (false, "timestamp-millis"),
        (true, "local-timestamp-millis"),
    ] {
        let limit = i64::MAX / 1_000;
        for value in [i64::MAX, i64::MIN, limit + 1, -limit - 1] {
            for values in [
                vec![Some(value)],
                vec![None, Some(value), None],
                vec![Some(0), None, Some(value)],
            ] {
                let dir = tempfile::tempdir().unwrap();
                let input = avro_timestamps(dir.path(), local, &values);
                for to in [
                    OutputFormat::Csv,
                    OutputFormat::Parquet,
                    OutputFormat::Jsonl,
                ] {
                    assert_refused(&input, to, label, value);
                }
            }
        }
    }
}

#[test]
fn avro_millisecond_timestamps_at_the_overflow_boundary_and_in_range_still_convert() {
    for local in [false, true] {
        let limit = i64::MAX / 1_000;
        let values = [Some(limit), None, Some(-limit), Some(0)];
        let dir = tempfile::tempdir().unwrap();
        let input = avro_timestamps(dir.path(), local, &values);
        let output = convert_as(&input, OutputFormat::Arrow).unwrap();
        let expected: Vec<Option<i64>> = values.iter().map(|v| v.map(|v| v * 1_000)).collect();
        assert_eq!(output_micros(&output, Container::Arrow), expected);

        let in_range = [Some(253_402_300_799_000), None, Some(-62_135_596_800_000)];
        let input = avro_timestamps(dir.path(), local, &in_range);
        let text = std::fs::read_to_string(convert_as(&input, OutputFormat::Csv).unwrap()).unwrap();
        assert_eq!(
            text.lines().collect::<Vec<_>>(),
            ["v", "9999-12-31T23:59:59", "\"\"", "0001-01-01T00:00:00"]
        );
    }
}

#[test]
fn a_null_slot_hiding_an_overflowing_value_stays_null() {
    let nulls = || Some(NullBuffer::from(vec![true, false, true]));
    let columns: [(&str, ArrayRef); 3] = [
        (
            "Timestamp(Second)",
            Arc::new(TimestampSecondArray::new(
                ScalarBuffer::from(vec![1, i64::MAX, 3]),
                nulls(),
            )),
        ),
        (
            "Timestamp(Millisecond)",
            Arc::new(TimestampMillisecondArray::new(
                ScalarBuffer::from(vec![1, i64::MIN, 3]),
                nulls(),
            )),
        ),
        (
            "Date64",
            Arc::new(Date64Array::new(
                ScalarBuffer::from(vec![1, i64::MAX, 3]),
                nulls(),
            )),
        ),
    ];
    for (label, array) in columns {
        let dir = tempfile::tempdir().unwrap();
        let input = write_binary(dir.path(), Container::Arrow, array);
        let output = convert_as(&input, OutputFormat::Parquet).unwrap();
        let batches = read_batches(&output, Container::Parquet);
        assert_eq!(batches[0].column(0).null_count(), 1, "{label}");
        assert_eq!(batches[0].column(0).len(), 3, "{label}");
    }
}
