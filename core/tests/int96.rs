use crate::common;
use crate::common::options::options_for;

use arrow::array::{ArrayRef, AsArray, RecordBatch};
use arrow::datatypes::{DataType as ArrowType, Field, Schema, TimeUnit, TimestampMicrosecondType};
use chrono::NaiveDateTime;
use common::{convert_to, inspect};
use iqleb_core::{convert, OutputFormat, StatsSource};
use parquet::arrow::arrow_reader::ParquetRecordBatchReaderBuilder;
use parquet::arrow::{encode_arrow_schema, ARROW_SCHEMA_META_KEY};
use parquet::data_type::{
    ByteArray, ByteArrayType, DataType, FixedLenByteArray, FixedLenByteArrayType, Int64Type, Int96,
    Int96Type,
};
use parquet::file::metadata::KeyValue;
use parquet::file::properties::{EnabledStatistics, WriterProperties};
use parquet::file::writer::{SerializedFileWriter, SerializedRowGroupWriter};
use parquet::schema::parser::parse_message_type;
use serde_json::{json, Value};
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::Arc;

const INSTANTS: [&str; 3] = [
    "2024-05-06T07:08:09.123456",
    "9999-12-31T00:00:00",
    "0001-01-01T00:00:00",
];
const LOADED: &str = "2026-09-24T12:34:56.654321";
const SUB_MICRO_NANOS: i64 = 789;
const DAY_MICROS: i64 = 86_400_000_000;
const JULIAN_DAY_OF_UNIX_EPOCH: i64 = 2_440_588;

const SPARK_MESSAGE: &str = "message spark_schema {
    required int64 id;
    optional int96 valid_to;
    optional group period { optional int96 start; optional int64 end (TIMESTAMP(NANOS,false)); }
    optional group history (LIST) { repeated group list { optional int96 element; } }
    optional group events (MAP) {
        repeated group key_value { required binary key (UTF8); optional int96 value; }
    }
    optional int64 loaded (TIMESTAMP(NANOS,false));
}";

fn micros(at: &str) -> i64 {
    NaiveDateTime::parse_from_str(at, "%Y-%m-%dT%H:%M:%S%.f")
        .unwrap()
        .and_utc()
        .timestamp_micros()
}

fn loaded_nanos() -> i64 {
    micros(LOADED) * 1_000 + SUB_MICRO_NANOS
}

fn int96(at: &str) -> Int96 {
    let micros = micros(at);
    let nanos = micros.rem_euclid(DAY_MICROS) * 1_000 + SUB_MICRO_NANOS;
    let day = micros.div_euclid(DAY_MICROS) + JULIAN_DAY_OF_UNIX_EPOCH;
    Int96::from(vec![nanos as u32, (nanos >> 32) as u32, day as u32])
}

fn write_column<T: DataType>(
    row_group: &mut SerializedRowGroupWriter<File>,
    values: &[T::T],
    definition: Option<&[i16]>,
    repetition: Option<&[i16]>,
) {
    let mut column = row_group.next_column().unwrap().unwrap();
    column
        .typed::<T>()
        .write_batch(values, definition, repetition)
        .unwrap();
    column.close().unwrap();
}

fn write_parquet(
    path: &Path,
    message: &str,
    metadata: Option<Vec<KeyValue>>,
    columns: impl FnOnce(&mut SerializedRowGroupWriter<File>),
) {
    let schema = Arc::new(parse_message_type(message).unwrap());
    let properties = Arc::new(
        WriterProperties::builder()
            .set_key_value_metadata(metadata)
            .build(),
    );
    let mut writer =
        SerializedFileWriter::new(File::create(path).unwrap(), schema, properties).unwrap();
    let mut row_group = writer.next_row_group().unwrap();
    columns(&mut row_group);
    row_group.close().unwrap();
    writer.close().unwrap();
}

fn int96s() -> Vec<Int96> {
    INSTANTS.iter().map(|at| int96(at)).collect()
}

fn levels(level: i16) -> Vec<i16> {
    vec![level; INSTANTS.len()]
}

fn write_spark_parquet(path: &Path) {
    let instants = int96s();
    let loaded = vec![loaded_nanos(); INSTANTS.len()];
    let keys = vec![ByteArray::from("seen"); INSTANTS.len()];
    write_parquet(path, SPARK_MESSAGE, None, |row_group| {
        write_column::<Int64Type>(row_group, &[1, 2, 3], None, None);
        write_column::<Int96Type>(row_group, &instants, Some(&levels(1)), None);
        write_column::<Int96Type>(row_group, &instants, Some(&levels(2)), None);
        write_column::<Int64Type>(row_group, &loaded, Some(&levels(2)), None);
        write_column::<Int96Type>(row_group, &instants, Some(&levels(3)), Some(&levels(0)));
        write_column::<ByteArrayType>(row_group, &keys, Some(&levels(2)), Some(&levels(0)));
        write_column::<Int96Type>(row_group, &instants, Some(&levels(3)), Some(&levels(0)));
        write_column::<Int64Type>(row_group, &loaded, Some(&levels(1)), None);
    });
}

fn spark_parquet(dir: &Path) -> PathBuf {
    let path = dir.join("spark.parquet");
    write_spark_parquet(&path);
    path
}

fn spark_rows() -> Vec<Value> {
    INSTANTS
        .iter()
        .enumerate()
        .map(|(index, at)| {
            json!({
                "id": index + 1,
                "valid_to": at,
                "period": {"start": at, "end": LOADED},
                "history": [at],
                "events": {"seen": at},
                "loaded": LOADED,
            })
        })
        .collect()
}

fn jsonl_rows(path: &Path) -> Vec<Value> {
    std::fs::read_to_string(path)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

fn converted(input: &Path, name: &str, to: OutputFormat) -> PathBuf {
    let output = input.with_file_name(name);
    let options = options_for(to);
    convert(input, &output, &options, |_| {}).unwrap();
    output
}

fn read_back(path: &Path) -> RecordBatch {
    let mut batches = ParquetRecordBatchReaderBuilder::try_new(File::open(path).unwrap())
        .unwrap()
        .build()
        .unwrap();
    let batch = batches.next().unwrap().unwrap();
    assert!(batches.next().is_none());
    batch
}

fn micros_of(array: &ArrayRef) -> Vec<i64> {
    array
        .as_primitive::<TimestampMicrosecondType>()
        .values()
        .to_vec()
}

#[test]
fn int96_timestamps_keep_dates_outside_the_nanosecond_range_in_jsonl_and_csv() {
    let dir = tempfile::tempdir().unwrap();
    let input = spark_parquet(dir.path());

    assert_eq!(
        jsonl_rows(&convert_to(&input, OutputFormat::Jsonl)),
        spark_rows()
    );

    let csv = std::fs::read_to_string(convert_to(&input, OutputFormat::Csv)).unwrap();
    let mut lines = csv.lines();
    assert_eq!(
        lines.next(),
        Some("id,valid_to,period,history,events,loaded")
    );
    for (index, at) in INSTANTS.iter().enumerate() {
        assert_eq!(
            lines.next().unwrap(),
            format!(
                "{},{at},\"{{\"\"start\"\":\"\"{at}\"\",\"\"end\"\":\"\"{LOADED}\"\"}}\",\"[\"\"{at}\"\"]\",\"{{\"\"seen\"\":\"\"{at}\"\"}}\",{LOADED}",
                index + 1
            )
        );
    }
    assert_eq!(lines.next(), None);

    let sample: Vec<Option<String>> = inspect(&input)
        .sample
        .into_iter()
        .map(|row| row[1].clone())
        .collect();
    assert_eq!(sample, INSTANTS.map(|at| Some(at.to_string())));
}

#[test]
fn int96_timestamps_keep_their_values_in_parquet_output_at_every_nesting_level() {
    let dir = tempfile::tempdir().unwrap();
    let input = spark_parquet(dir.path());
    let batch = read_back(&converted(&input, "copy.parquet", OutputFormat::Parquet));
    let instants = INSTANTS.map(micros).to_vec();
    let loaded = vec![micros(LOADED); INSTANTS.len()];
    let column = |name: &str| batch.column_by_name(name).unwrap().clone();
    let period = column("period");
    let period = period.as_struct();

    assert_eq!(micros_of(&column("valid_to")), instants);
    assert_eq!(micros_of(period.column_by_name("start").unwrap()), instants);
    assert_eq!(micros_of(period.column_by_name("end").unwrap()), loaded);
    assert_eq!(
        micros_of(column("history").as_list::<i32>().values()),
        instants
    );
    assert_eq!(micros_of(column("events").as_map().values()), instants);
    assert_eq!(micros_of(&column("loaded")), loaded);
}

#[test]
fn int96_timestamps_beside_an_interval_column_keep_their_dates() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("interval.parquet");
    let year = FixedLenByteArray::from([12u32, 0, 0].map(u32::to_le_bytes).concat());
    write_parquet(
        &input,
        "message m { optional int96 at; optional fixed_len_byte_array(12) iv (INTERVAL); }",
        None,
        |row_group| {
            write_column::<Int96Type>(row_group, &int96s(), Some(&levels(1)), None);
            write_column::<FixedLenByteArrayType>(
                row_group,
                &vec![year; INSTANTS.len()],
                Some(&levels(1)),
                None,
            );
        },
    );

    assert_eq!(
        jsonl_rows(&convert_to(&input, OutputFormat::Jsonl)),
        INSTANTS.map(|at| json!({"at": at, "iv": "P1Y"})).to_vec()
    );
}

#[test]
fn int96_timestamps_in_two_level_lists_and_repeated_fields_keep_their_dates() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("legacy.parquet");
    write_parquet(
        &input,
        "message m { optional group history (LIST) { repeated int96 array; } repeated int96 seen; }",
        None, |row_group| {
            write_column::<Int96Type>(row_group, &int96s(), Some(&levels(2)), Some(&levels(0)));
            write_column::<Int96Type>(row_group, &int96s(), Some(&levels(1)), Some(&levels(0)));
        },
    );

    assert_eq!(
        jsonl_rows(&convert_to(&input, OutputFormat::Jsonl)),
        INSTANTS
            .map(|at| json!({"history": [at], "seen": [at]}))
            .to_vec()
    );
}

#[test]
fn int96_timestamps_beside_an_always_null_int96_column_keep_their_dates() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("unknown.parquet");
    write_parquet(
        &input,
        "message m { optional int96 unset (UNKNOWN); optional int96 at; }",
        None,
        |row_group| {
            write_column::<Int96Type>(row_group, &[], Some(&levels(0)), None);
            write_column::<Int96Type>(row_group, &int96s(), Some(&levels(1)), None);
        },
    );

    assert_eq!(
        jsonl_rows(&convert_to(&input, OutputFormat::Jsonl)),
        INSTANTS.map(|at| json!({"unset": null, "at": at})).to_vec()
    );
}

#[test]
fn an_int96_file_with_an_empty_group_still_converts() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("empty_group.parquet");
    write_parquet(
        &input,
        "message m { optional int96 at; optional group nothing {} }",
        None,
        |row_group| {
            write_column::<Int96Type>(row_group, &[int96(INSTANTS[0])], Some(&[1]), None);
        },
    );

    assert_eq!(
        jsonl_rows(&convert_to(&input, OutputFormat::Jsonl)),
        [json!({"at": INSTANTS[0], "nothing": null})]
    );
}

#[test]
fn an_interval_column_beside_an_empty_group_keeps_its_values() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("interval_empty_group.parquet");
    let year = FixedLenByteArray::from([12u32, 0, 0].map(u32::to_le_bytes).concat());
    write_parquet(
        &input,
        "message m { optional fixed_len_byte_array(12) iv (INTERVAL); optional group e {} }",
        None,
        |row_group| {
            write_column::<FixedLenByteArrayType>(row_group, &[year], Some(&[1]), None);
        },
    );

    assert_eq!(
        jsonl_rows(&convert_to(&input, OutputFormat::Jsonl)),
        [json!({"iv": "P1Y", "e": null})]
    );
}

#[test]
fn an_int96_column_keeps_the_unit_a_recorded_arrow_schema_gives_it() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("recorded.parquet");
    let recorded = Schema::new(vec![Field::new(
        "at",
        ArrowType::Timestamp(TimeUnit::Millisecond, None),
        true,
    )]);
    write_parquet(
        &input,
        "message m { optional int96 at; }",
        Some(vec![KeyValue::new(
            ARROW_SCHEMA_META_KEY.to_string(),
            encode_arrow_schema(&recorded),
        )]),
        |row_group| {
            write_column::<Int96Type>(row_group, &int96s(), Some(&levels(1)), None);
        },
    );

    assert_eq!(
        jsonl_rows(&convert_to(&input, OutputFormat::Jsonl)),
        [
            "2024-05-06T07:08:09.123",
            "9999-12-31T00:00:00",
            "0001-01-01T00:00:00"
        ]
        .map(|at| json!({"at": at}))
        .to_vec()
    );
}

fn int96_beside_statistics(path: &Path, statistics: EnabledStatistics) {
    let schema = Arc::new(
        parse_message_type("message m { required int64 id; optional int96 at; }").unwrap(),
    );
    let properties = Arc::new(
        WriterProperties::builder()
            .set_column_statistics_enabled("at".into(), statistics)
            .build(),
    );
    let mut writer =
        SerializedFileWriter::new(File::create(path).unwrap(), schema, properties).unwrap();
    let mut row_group = writer.next_row_group().unwrap();
    write_column::<Int64Type>(&mut row_group, &[1, 2, 3, 4], None, None);
    write_column::<Int96Type>(&mut row_group, &int96s(), Some(&[1, 0, 1, 1]), None);
    row_group.close().unwrap();
    writer.close().unwrap();
}

fn assert_int96_extremes(path: &Path) {
    let info = inspect(path);
    let at = info.columns.iter().find(|c| c.name == "at").unwrap();
    assert_eq!(info.stats_scope.source, StatsSource::Scan);
    assert_eq!(at.stats.null_count, Some(1));
    assert_eq!(at.stats.min.as_deref(), Some("0001-01-01T00:00:00"));
    assert_eq!(at.stats.max.as_deref(), Some("9999-12-31T00:00:00"));
}

#[test]
fn an_int96_column_without_statistics_beside_a_column_with_them_reports_its_extremes() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("beside.parquet");
    int96_beside_statistics(&input, EnabledStatistics::None);
    assert_int96_extremes(&input);
}

#[test]
fn an_int96_column_with_footer_statistics_reports_extremes_from_a_scan() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("with_stats.parquet");
    int96_beside_statistics(&input, EnabledStatistics::Chunk);
    assert_int96_extremes(&input);
}

#[test]
fn a_column_without_statistics_beside_one_with_them_is_scanned() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("mixed_stats.parquet");
    let schema =
        Arc::new(parse_message_type("message m { optional int64 a; optional int64 b; }").unwrap());
    let properties = Arc::new(
        WriterProperties::builder()
            .set_column_statistics_enabled("b".into(), EnabledStatistics::None)
            .build(),
    );
    let mut writer =
        SerializedFileWriter::new(File::create(&input).unwrap(), schema, properties).unwrap();
    let mut row_group = writer.next_row_group().unwrap();
    write_column::<Int64Type>(&mut row_group, &[1, 2, 3], Some(&[1, 1, 1]), None);
    write_column::<Int64Type>(&mut row_group, &[10, 30], Some(&[1, 0, 1]), None);
    row_group.close().unwrap();
    writer.close().unwrap();
    let info = inspect(&input);
    assert_eq!(info.stats_scope.source, StatsSource::Scan);
    for (name, nulls, min, max) in [("a", 0, "1", "3"), ("b", 1, "10", "30")] {
        let column = info.columns.iter().find(|c| c.name == name).unwrap();
        assert_eq!(column.stats.null_count, Some(nulls), "{name}");
        assert_eq!(column.stats.min.as_deref(), Some(min), "{name}");
        assert_eq!(column.stats.max.as_deref(), Some(max), "{name}");
    }
}

fn single_int96(path: &Path, metadata: KeyValue, at: &str) {
    write_parquet(
        path,
        "message m { required int96 at; }",
        Some(vec![metadata]),
        |row_group| write_column::<Int96Type>(row_group, &[int96(at)], None, None),
    );
}

#[test]
fn footer_entries_that_record_no_arrow_schema_leave_int96_dates_in_microseconds() {
    let dir = tempfile::tempdir().unwrap();
    for (name, entry) in [
        (
            "other",
            KeyValue::new("writer".to_string(), "x".to_string()),
        ),
        (
            "empty",
            KeyValue::new(ARROW_SCHEMA_META_KEY.to_string(), None::<String>),
        ),
    ] {
        let path = dir.path().join(format!("{name}.parquet"));
        single_int96(&path, entry, "9999-12-31T00:00:00");
        let csv = std::fs::read_to_string(convert_to(&path, OutputFormat::Csv)).unwrap();
        assert!(csv.contains("9999-12-31T00:00:00"), "{name}: {csv}");
    }
}

#[test]
fn an_int96_column_recorded_as_nanoseconds_is_noted_as_truncated() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("hinted.parquet");
    let recorded = Schema::new(vec![Field::new(
        "at",
        ArrowType::Timestamp(TimeUnit::Nanosecond, None),
        false,
    )]);
    let hint = KeyValue::new(
        ARROW_SCHEMA_META_KEY.to_string(),
        encode_arrow_schema(&recorded),
    );
    single_int96(&path, hint, "2024-05-06T07:08:09.123456");
    let options = options_for(OutputFormat::Csv);
    let report = convert(&path, &path.with_extension("csv"), &options, |_| {}).unwrap();
    assert!(
        report.notes.iter().any(|note| note.contains("at ns -> us")),
        "{:?}",
        report.notes
    );
}
