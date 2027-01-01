use super::support::*;
use arrow::array::{ArrayRef, Date32Array};
use iqleb_core::OutputFormat;
use serde_json::json;
use std::sync::Arc;

const LAST_DAY_OF_YEAR_9999: i32 = 2_932_896;

const FIRST_DAY_OF_YEAR_10000: i32 = 2_932_897;

const FIRST_DAY_OF_YEAR_1: i32 = -719_162;

const LAST_DAY_OF_YEAR_0: i32 = -719_163;

const LAST_US_OF_YEAR_9999: i64 = 253_402_300_799_999_999;

const FIRST_US_OF_YEAR_10000: i64 = 253_402_300_800_000_000;

const FIRST_US_OF_YEAR_1: i64 = -62_135_596_800_000_000;

const LAST_US_OF_YEAR_0: i64 = -62_135_596_800_000_001;

fn year_limited_formats() -> [OutputFormat; 5] {
    [
        OutputFormat::Csv,
        OutputFormat::Tsv,
        OutputFormat::Psv,
        OutputFormat::Json,
        OutputFormat::Jsonl,
    ]
}

#[test]
fn text_outputs_refuse_dates_outside_years_0001_to_9999() {
    for value in [FIRST_DAY_OF_YEAR_10000, LAST_DAY_OF_YEAR_0] {
        let batches = [
            one_column_batch("date", Arc::new(Date32Array::from(vec![Some(0)]))),
            one_column_batch("date", Arc::new(Date32Array::from(vec![Some(value)]))),
        ];
        for to in year_limited_formats() {
            let (error, path) = refusal(&batches, to);
            assert_temporal_error(&error, &path, "date", "Date32", value);
        }
    }
}

#[test]
fn text_outputs_refuse_timestamps_outside_years_0001_to_9999() {
    for value in [FIRST_US_OF_YEAR_10000, LAST_US_OF_YEAR_0] {
        let batches = [
            one_column_batch("timestamp", micros(vec![Some(0)])),
            one_column_batch("timestamp", micros(vec![Some(value)])),
        ];
        for to in year_limited_formats() {
            let (error, path) = refusal(&batches, to);
            assert_temporal_error(&error, &path, "timestamp", "Timestamp(Microsecond)", value);
        }
    }
}

#[test]
fn nested_json_text_refuses_years_outside_0001_to_9999() {
    let dates: ArrayRef = Arc::new(Date32Array::from(vec![Some(FIRST_DAY_OF_YEAR_10000)]));
    let stamps = micros(vec![Some(LAST_US_OF_YEAR_0)]);
    for (array, datatype, value) in [
        (dates, "Date32", FIRST_DAY_OF_YEAR_10000.to_string()),
        (
            stamps,
            "Timestamp(Microsecond)",
            LAST_US_OF_YEAR_0.to_string(),
        ),
    ] {
        let batch = nested_temporal_batch("when", array);
        for to in [OutputFormat::Csv, OutputFormat::Json] {
            let (error, path) = refusal(std::slice::from_ref(&batch), to);
            assert_temporal_error(&error, &path, "payload.when", datatype, &value);
        }
    }
}

#[test]
fn text_outputs_keep_the_first_and_last_instants_of_years_0001_to_9999() {
    let batch = temporal_batch(
        vec![Some(FIRST_DAY_OF_YEAR_1), Some(LAST_DAY_OF_YEAR_9999)],
        vec![Some(FIRST_US_OF_YEAR_1), Some(LAST_US_OF_YEAR_9999)],
    );
    let expected = vec![
        json!({"date": "0001-01-01", "timestamp": "0001-01-01T00:00:00"}),
        json!({"date": "9999-12-31", "timestamp": "9999-12-31T23:59:59.999999"}),
    ];
    for to in year_limited_formats() {
        let dir = tempfile::tempdir().expect("test directory");
        let input = fixture(dir.path(), Binary::Arrow, std::slice::from_ref(&batch));
        let output = convert_to(&input, to, "edges");
        match to {
            OutputFormat::Json => assert_eq!(json_rows(&output, false), expected),
            OutputFormat::Jsonl => assert_eq!(json_rows(&output, true), expected),
            _ => {
                let text = std::fs::read_to_string(&output).expect("read delimited output");
                assert!(text.contains("0001-01-01"), "{to}: {text}");
                assert!(text.contains("9999-12-31"), "{to}: {text}");
                assert!(text.contains("9999-12-31T23:59:59.999999"), "{to}: {text}");
            }
        }
    }
}
