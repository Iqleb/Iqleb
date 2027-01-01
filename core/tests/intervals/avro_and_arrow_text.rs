use super::support::*;
use crate::common;
use crate::common::ipc_file::ipc_file;
use apache_avro::types::Value as AvroValue;
use apache_avro::{Codec, Days, Duration, Millis, Months, Schema as AvroSchema, Writer};
use arrow::array::{
    ArrayRef, DictionaryArray, DurationMicrosecondArray, DurationMillisecondArray,
    DurationNanosecondArray, DurationSecondArray, Int8Array, IntervalDayTimeArray,
    IntervalMonthDayNanoArray, IntervalYearMonthArray, RecordBatch,
};
use arrow::datatypes::{IntervalDayTime, IntervalMonthDayNano};
use common::convert_to;
use iqleb_core::OutputFormat;
use std::fs::File;
use std::path::Path;
use std::sync::Arc;

fn write_avro(path: &Path, periods: &[Option<[u32; 3]>]) {
    let schema = AvroSchema::parse_str(
        r#"{"type":"record","name":"Row","fields":[
          {"name":"iv","type":["null",{"type":"fixed","name":"Iv","size":12,"logicalType":"duration"}]},
          {"name":"nested","type":{"type":"record","name":"Nested","fields":[
            {"name":"iv","type":{"type":"fixed","name":"NestedIv","size":12,"logicalType":"duration"}}
          ]}}
        ]}"#,
    )
    .unwrap();
    let mut writer = Writer::with_codec(&schema, File::create(path).unwrap(), Codec::Null).unwrap();
    for period in periods {
        let duration = |[months, days, millis]: [u32; 3]| {
            AvroValue::Duration(Duration::new(
                Months::new(months),
                Days::new(days),
                Millis::new(millis),
            ))
        };
        let iv = match period {
            Some(parts) => AvroValue::Union(1, Box::new(duration(*parts))),
            None => AvroValue::Union(0, Box::new(AvroValue::Null)),
        };
        let nested = AvroValue::Record(vec![(
            "iv".to_string(),
            duration(period.unwrap_or_default()),
        )]);
        writer
            .append_value(AvroValue::Record(vec![
                ("iv".to_string(), iv),
                ("nested".to_string(), nested),
            ]))
            .unwrap();
    }
    writer.flush().unwrap();
}

fn write_arrow(path: &Path, column: ArrayRef) {
    let batch = RecordBatch::try_from_iter([("iv", column)]).unwrap();
    std::fs::write(path, ipc_file(&batch)).unwrap();
}

fn month_day_nano(periods: &[Option<[u32; 3]>]) -> ArrayRef {
    Arc::new(IntervalMonthDayNanoArray::from(
        periods
            .iter()
            .map(|period| {
                period.map(|[months, days, millis]| {
                    IntervalMonthDayNano::new(
                        months as i32,
                        days as i32,
                        i64::from(millis) * 1_000_000,
                    )
                })
            })
            .collect::<Vec<_>>(),
    ))
}

#[test]
fn avro_durations_are_iso_8601_text_at_the_top_level_and_nested() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("durations.avro");
    write_avro(&input, &periods_with_a_null());

    let jsonl = convert_to(&input, OutputFormat::Jsonl);
    let rows = jsonl_rows(&jsonl);
    let top: Vec<Option<String>> = rows
        .iter()
        .map(|row| row["iv"].as_str().map(str::to_string))
        .collect();
    assert_eq!(top, texts_with_a_null());
    let nested: Vec<&str> = rows
        .iter()
        .map(|row| row["nested"]["iv"].as_str().unwrap())
        .collect();
    assert_eq!(nested, ["P1Y", "P1M2DT3S", "P3M", "PT36H", "PT0S"]);
    assert_eq!(sample_column(&input, 0), texts_with_a_null());
}

#[test]
fn arrow_intervals_and_durations_are_iso_8601_text() {
    let dir = tempfile::tempdir().unwrap();
    let cases: Vec<(&str, ArrayRef, Vec<Option<&str>>)> = vec![
        (
            "month_day_nano",
            Arc::new(IntervalMonthDayNanoArray::from(vec![
                Some(IntervalMonthDayNano::new(0, 0, 0)),
                Some(IntervalMonthDayNano::new(-1, -2, -3_000_000_000)),
                Some(IntervalMonthDayNano::new(1, -2, 0)),
                Some(IntervalMonthDayNano::new(-13, 1, -500_000_000)),
                Some(IntervalMonthDayNano::new(0, 0, 1)),
                None,
            ])),
            vec![
                Some("PT0S"),
                Some("-P1M2DT3S"),
                Some("P1M-2D"),
                Some("P-1Y-1M1DT-0.5S"),
                Some("PT0.000000001S"),
                None,
            ],
        ),
        (
            "day_time",
            Arc::new(IntervalDayTimeArray::from(vec![
                Some(IntervalDayTime::new(2, 3_000)),
                Some(IntervalDayTime::new(-1, 0)),
            ])),
            vec![Some("P2DT3S"), Some("-P1D")],
        ),
        (
            "year_month",
            Arc::new(IntervalYearMonthArray::from(vec![Some(14), Some(-3)])),
            vec![Some("P1Y2M"), Some("-P3M")],
        ),
        (
            "seconds",
            Arc::new(DurationSecondArray::from(vec![
                Some(0),
                Some(90),
                Some(i64::MAX),
                Some(i64::MIN),
            ])),
            vec![
                Some("PT0S"),
                Some("PT1M30S"),
                Some("PT2562047788015215H30M7S"),
                Some("-PT2562047788015215H30M8S"),
            ],
        ),
        (
            "milliseconds",
            Arc::new(DurationMillisecondArray::from(vec![
                Some(129_600_000),
                Some(-1_500),
            ])),
            vec![Some("PT36H"), Some("-PT1.5S")],
        ),
        (
            "microseconds",
            Arc::new(DurationMicrosecondArray::from(vec![Some(3_000_000)])),
            vec![Some("PT3S")],
        ),
        (
            "nanoseconds",
            Arc::new(DurationNanosecondArray::from(vec![
                Some(1),
                Some(-500_000_000),
            ])),
            vec![Some("PT0.000000001S"), Some("-PT0.5S")],
        ),
        (
            "dictionary",
            Arc::new(DictionaryArray::new(
                Int8Array::from(vec![1, 0, 1]),
                Arc::new(IntervalMonthDayNanoArray::from(vec![
                    IntervalMonthDayNano::new(12, 0, 0),
                    IntervalMonthDayNano::new(0, 1, 0),
                ])),
            )),
            vec![Some("P1D"), Some("P1Y"), Some("P1D")],
        ),
    ];
    for (name, column, expected) in cases {
        let input = dir.path().join(format!("{name}.arrow"));
        write_arrow(&input, column);
        let expected = owned(&expected);
        assert_eq!(column_texts(&input, "iv"), expected, "{name}");
        assert_eq!(sample_column(&input, 0), expected, "{name}");
    }
}

#[test]
fn parquet_avro_and_arrow_write_the_same_period_as_the_same_text() {
    let dir = tempfile::tempdir().unwrap();
    let periods = periods_with_a_null();
    let parquet = dir.path().join("same.parquet");
    write_parquet(&parquet, PARQUET_INTERVALS, &[&periods], None);
    let avro = dir.path().join("same_avro.avro");
    write_avro(&avro, &periods);
    let arrow = dir.path().join("same_arrow.arrow");
    write_arrow(&arrow, month_day_nano(&periods));
    for input in [parquet, avro, arrow] {
        assert_eq!(column_texts(&input, "iv"), texts_with_a_null(), "{input:?}");
    }
}
