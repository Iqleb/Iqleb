use super::support::*;
use crate::common::parquet_footer::parquet_bytes;
use arrow::array::{
    ArrayRef, DurationMillisecondArray, IntervalDayTimeArray, IntervalYearMonthArray, RecordBatch,
    StructArray,
};
use arrow::datatypes::{DataType, Field, IntervalDayTime, IntervalUnit};
use iqleb_core::{convert, ConvertOptions, OutputFormat};
use parquet::arrow::ARROW_SCHEMA_META_KEY;
use parquet::file::metadata::KeyValue;
use std::sync::Arc;

#[test]
fn parquet_written_from_arrow_keeps_the_signed_arrow_intervals_and_durations() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("from_arrow.parquet");
    let year_month: ArrayRef =
        Arc::new(IntervalYearMonthArray::from(vec![Some(14), Some(-3), None]));
    let nested = StructArray::from(vec![(
        Arc::new(Field::new(
            "iv",
            DataType::Interval(IntervalUnit::YearMonth),
            true,
        )),
        year_month.clone(),
    )]);
    let batch = RecordBatch::try_from_iter([
        ("year_month", year_month),
        (
            "day_time",
            Arc::new(IntervalDayTimeArray::from(vec![
                Some(IntervalDayTime::new(2, 3_000)),
                Some(IntervalDayTime::new(-1, -500)),
                None,
            ])) as ArrayRef,
        ),
        (
            "duration",
            Arc::new(DurationMillisecondArray::from(vec![
                Some(129_600_000),
                Some(-1_500),
                None,
            ])) as ArrayRef,
        ),
        ("nested", Arc::new(nested) as ArrayRef),
    ])
    .unwrap();
    std::fs::write(&input, parquet_bytes(&batch, None)).unwrap();

    assert_eq!(
        column_texts(&input, "year_month"),
        owned(&[Some("P1Y2M"), Some("-P3M"), None])
    );
    assert_eq!(
        column_texts(&input, "day_time"),
        owned(&[Some("P2DT3S"), Some("-P1DT0.5S"), None])
    );
    assert_eq!(
        column_texts(&input, "duration"),
        owned(&[Some("PT36H"), Some("-PT1.5S"), None])
    );
    assert!(column_texts(&input, "nested")[0].is_some());
}

#[test]
fn an_arrow_schema_entry_without_a_value_keeps_the_raw_interval_read() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("empty_arrow_schema.parquet");
    write_parquet(
        &input,
        PARQUET_INTERVALS,
        &[&[Some([12, 0, 0]), Some([0, 0, 3_240_000_000])]],
        Some(vec![KeyValue::new(
            ARROW_SCHEMA_META_KEY.to_string(),
            None::<String>,
        )]),
    );
    assert_eq!(
        column_texts(&input, "iv"),
        owned(&[Some("P1Y"), Some("PT900H")])
    );
}

#[test]
fn an_undecodable_arrow_schema_entry_is_refused_as_invalid_data() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("garbage_arrow_schema.parquet");
    write_parquet(
        &input,
        PARQUET_INTERVALS,
        &[&[Some([12, 0, 0]), Some([0, 0, 3_240_000_000])]],
        Some(vec![KeyValue::new(
            ARROW_SCHEMA_META_KEY.to_string(),
            "not base64!".to_string(),
        )]),
    );
    let output = input.with_extension("jsonl");
    let options = ConvertOptions {
        to: OutputFormat::Jsonl,
        ..Default::default()
    };
    let error = convert(&input, &output, &options, |_| {}).unwrap_err();
    assert!(matches!(error, iqleb_core::IqlebError::InvalidData { .. }));
}
