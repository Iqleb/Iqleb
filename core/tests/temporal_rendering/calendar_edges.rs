use super::support::*;
use arrow::array::{Date32Array, RecordBatch, TimestampMicrosecondArray};
use iqleb_core::{inspect, IqlebError, OutputFormat};
use serde_json::json;
use std::path::Path;
use std::sync::Arc;

const DATE32_EDGES: [i32; 2] = [i32::MIN, i32::MAX];

const TIMESTAMP_US_EDGES: [i64; 2] = [i64::MIN, i64::MAX];

const TEXT_TEMPORAL_OUTPUTS: [OutputFormat; 3] =
    [OutputFormat::Json, OutputFormat::Jsonl, OutputFormat::Xlsx];

const EXCEL_FIRST_DAY: i32 = -25_567;

const EXCEL_FIRST_US: i64 = -2_208_988_800_000_000;

const DATE32_OUTSIDE_EXCEL: [(i32, &str); 5] = [
    (3_000_000, "10183-09-21"),
    (-719_163, "0000-12-31"),
    (EXCEL_FIRST_DAY - 1, "1899-12-31"),
    (-719_162, "0001-01-01"),
    (2_932_897, "10000-01-01"),
];

const TIMESTAMP_US_OUTSIDE_EXCEL: [(i64, &str); 6] = [
    (300_000_000_000_000_000, "11476-08-15T05:20:00"),
    (-62_135_596_801_000_000, "0000-12-31T23:59:59"),
    (EXCEL_FIRST_US - 1, "1899-12-31T23:59:59.999999"),
    (EXCEL_FIRST_US - 64_800_000_000, "1899-12-31T06:00:00"),
    (-62_135_596_800_000_000, "0001-01-01T00:00:00"),
    (253_402_300_800_000_000, "10000-01-01T00:00:00"),
];

fn assert_excel_calendar_error(error: &IqlebError, path: &str, column: &str, value: &str) {
    assert_eq!(error.kind(), "excel-date-out-of-range", "{error}");
    assert_eq!(
        error.fields(),
        vec![
            ("path", path.to_string()),
            ("column", column.to_string()),
            ("value", value.to_string()),
        ]
    );
    let message = error.to_string();
    for context in [path, column, value, "Excel", "1900-01-01", "9999-12-31"] {
        assert!(
            message.contains(context),
            "missing {context:?} in {message}"
        );
    }
    assert!(!message.contains('+'), "{message}");
    let advice = if value.starts_with("1899") || value.starts_with("0001") {
        "Convert to CSV, JSONL, or Parquet instead."
    } else {
        "Convert to Parquet instead."
    };
    assert!(message.ends_with(advice), "{message}");
}

fn excel_serials(path: &Path) -> Vec<Vec<f64>> {
    use calamine::{open_workbook_auto, Data, Reader};
    let mut workbook = open_workbook_auto(path).expect("open XLSX output");
    let sheet = workbook.sheet_names()[0].clone();
    let range = workbook.worksheet_range(&sheet).expect("read XLSX sheet");
    range
        .rows()
        .skip(1)
        .map(|row| {
            row.iter()
                .map(|cell| match cell {
                    Data::DateTime(serial) => serial.as_f64(),
                    other => panic!("expected a date-formatted cell, got {other:?}"),
                })
                .collect()
        })
        .collect()
}

fn temporal_values(batches: &[RecordBatch]) -> (Vec<Option<i32>>, Vec<Option<i64>>) {
    let mut dates = Vec::new();
    let mut timestamps = Vec::new();
    for batch in batches {
        dates.extend(
            batch
                .column(0)
                .as_any()
                .downcast_ref::<Date32Array>()
                .expect("Date32 output")
                .iter(),
        );
        timestamps.extend(
            batch
                .column(1)
                .as_any()
                .downcast_ref::<TimestampMicrosecondArray>()
                .expect("Timestamp(Microsecond) output")
                .iter(),
        );
    }
    (dates, timestamps)
}

#[test]
fn both_date32_edges_are_refused_for_json_jsonl_and_xlsx_after_a_successful_batch() {
    for edge in DATE32_EDGES {
        let batches = [
            one_column_batch("date", Arc::new(Date32Array::from(vec![Some(0), None]))),
            one_column_batch("date", Arc::new(Date32Array::from(vec![Some(edge)]))),
        ];
        for to in TEXT_TEMPORAL_OUTPUTS {
            let (error, path) = refusal(&batches, to);
            assert_temporal_error(&error, &path, "date", "Date32", edge);
        }
    }
}

#[test]
fn both_timestamp_edges_are_refused_for_json_jsonl_and_xlsx_after_a_successful_batch() {
    for edge in TIMESTAMP_US_EDGES {
        let batches = [
            one_column_batch("timestamp", micros(vec![Some(0), None])),
            one_column_batch("timestamp", micros(vec![Some(edge)])),
        ];
        for to in TEXT_TEMPORAL_OUTPUTS {
            let (error, path) = refusal(&batches, to);
            assert_temporal_error(&error, &path, "timestamp", "Timestamp(Microsecond)", edge);
        }
    }
}

#[test]
fn nested_temporal_edges_report_the_full_flattened_column_path() {
    for edge in DATE32_EDGES {
        let batches = [
            nested_temporal_batch("date", Arc::new(Date32Array::from(vec![Some(0), None]))),
            nested_temporal_batch("date", Arc::new(Date32Array::from(vec![Some(edge)]))),
        ];
        for to in [OutputFormat::Csv, OutputFormat::Xlsx] {
            let (error, path) = refusal(&batches, to);
            assert_temporal_error(&error, &path, "payload.date", "Date32", edge);
        }
    }

    for edge in TIMESTAMP_US_EDGES {
        let batches = [
            nested_temporal_batch("timestamp", micros(vec![Some(0), None])),
            nested_temporal_batch("timestamp", micros(vec![Some(edge)])),
        ];
        for to in [OutputFormat::Csv, OutputFormat::Xlsx] {
            let (error, path) = refusal(&batches, to);
            assert_temporal_error(
                &error,
                &path,
                "payload.timestamp",
                "Timestamp(Microsecond)",
                edge,
            );
        }
    }
}

#[test]
fn xlsx_refuses_date32_values_outside_excels_calendar_after_a_successful_batch() {
    for (edge, rendered) in DATE32_OUTSIDE_EXCEL {
        let batches = [
            one_column_batch(
                "date",
                Arc::new(Date32Array::from(vec![Some(EXCEL_FIRST_DAY), None])),
            ),
            one_column_batch("date", Arc::new(Date32Array::from(vec![Some(edge)]))),
        ];
        let (error, path) = refusal(&batches, OutputFormat::Xlsx);
        assert_excel_calendar_error(&error, &path, "date", rendered);
    }
}

#[test]
fn xlsx_refuses_timestamps_outside_excels_calendar_after_a_successful_batch() {
    for (edge, rendered) in TIMESTAMP_US_OUTSIDE_EXCEL {
        let batches = [
            one_column_batch("timestamp", micros(vec![Some(EXCEL_FIRST_US), None])),
            one_column_batch("timestamp", micros(vec![Some(edge)])),
        ];
        let (error, path) = refusal(&batches, OutputFormat::Xlsx);
        assert_excel_calendar_error(&error, &path, "timestamp", rendered);
    }
}

#[test]
fn xlsx_writes_the_first_and_last_days_of_excels_calendar_as_date_serials() {
    let dir = tempfile::tempdir().expect("test directory");
    let batch = temporal_batch(
        vec![Some(EXCEL_FIRST_DAY), Some(2_932_896)],
        vec![Some(EXCEL_FIRST_US), Some(253_402_257_600_000_000)],
    );
    let input = fixture(dir.path(), Binary::Arrow, &[batch]);
    let xlsx = convert_to(&input, OutputFormat::Xlsx, "calendar");
    assert_eq!(
        excel_serials(&xlsx),
        vec![vec![1.0, 1.0], vec![2_958_465.0, 2_958_465.5]]
    );
}

#[test]
fn supported_temporal_values_and_genuine_nulls_keep_their_existing_rendering() {
    let dir = tempfile::tempdir().expect("test directory");
    let batch = temporal_batch(
        vec![Some(19_737), None],
        vec![Some(1_705_314_600_123_456), None],
    );
    let input = fixture(dir.path(), Binary::Arrow, &[batch]);
    let expected = vec![
        json!({"date": "2024-01-15", "timestamp": "2024-01-15T10:30:00.123456"}),
        json!({"date": null, "timestamp": null}),
    ];

    let json = convert_to(&input, OutputFormat::Json, "supported");
    assert_eq!(json_rows(&json, false), expected);
    let jsonl = convert_to(&input, OutputFormat::Jsonl, "supported");
    assert_eq!(json_rows(&jsonl, true), expected);

    let xlsx = convert_to(&input, OutputFormat::Xlsx, "supported");
    let sample = inspect(&xlsx, None)
        .expect("inspect supported XLSX output")
        .sample;
    assert_eq!(sample.len(), 2);
    assert!(sample[0][0].is_some(), "supported date must not be blank");
    assert!(
        sample[0][1].is_some(),
        "supported timestamp must not be blank"
    );
    assert_eq!(sample[1], vec![None, None], "genuine nulls stay blank");
}

#[test]
fn binary_outputs_preserve_raw_temporal_values_at_both_signed_edges() {
    let expected_dates = vec![Some(i32::MIN), Some(i32::MAX), None, Some(0)];
    let expected_timestamps = vec![Some(i64::MIN), Some(i64::MAX), None, Some(0)];
    let batch = temporal_batch(expected_dates.clone(), expected_timestamps.clone());

    for (from, to, output_format) in [
        (Binary::Arrow, Binary::Parquet, OutputFormat::Parquet),
        (Binary::Parquet, Binary::Arrow, OutputFormat::Arrow),
    ] {
        let dir = tempfile::tempdir().expect("test directory");
        let input = fixture(dir.path(), from, std::slice::from_ref(&batch));
        let output = convert_to(&input, output_format, "roundtrip");
        let (dates, timestamps) = temporal_values(&to.read_batches(&output));
        assert_eq!(dates, expected_dates);
        assert_eq!(timestamps, expected_timestamps);
    }
}
