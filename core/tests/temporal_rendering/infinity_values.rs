use super::support::*;
use crate::common::options::options_for;
use arrow::array::{Date32Array, RecordBatch, TimestampMicrosecondArray};
use arrow::datatypes::{DataType, Field, Schema, TimeUnit};
use iqleb_core::{convert, inspect, OutputFormat, StatsSource};
use std::path::{Path, PathBuf};
use std::sync::Arc;

const IN_RANGE_US: i64 = 1_704_067_200_000_000;

const IN_RANGE_DAY: i32 = 19_723;

fn infinity_batch(valid_to: Vec<Option<i64>>, ends_on: Vec<Option<i32>>) -> RecordBatch {
    let ids = arrow::array::Int64Array::from((1..=valid_to.len() as i64).collect::<Vec<_>>());
    let schema = Arc::new(Schema::new(vec![
        Field::new("id", DataType::Int64, true),
        Field::new(
            "valid_to",
            DataType::Timestamp(TimeUnit::Microsecond, None),
            true,
        ),
        Field::new("ends_on", DataType::Date32, true),
    ]));
    RecordBatch::try_new(
        schema,
        vec![
            Arc::new(ids),
            Arc::new(TimestampMicrosecondArray::from(valid_to)),
            Arc::new(Date32Array::from(ends_on)),
        ],
    )
    .expect("build infinity fixture batch")
}

fn infinity_parquet(dir: &Path) -> PathBuf {
    let batch = infinity_batch(
        vec![Some(i64::MAX), Some(IN_RANGE_US)],
        vec![Some(i32::MAX), Some(IN_RANGE_DAY)],
    );
    fixture(dir, Binary::Parquet, &[batch])
}

fn delimited_formats() -> [OutputFormat; 3] {
    [OutputFormat::Csv, OutputFormat::Tsv, OutputFormat::Psv]
}

#[test]
fn inspect_reports_schema_rows_stats_and_a_marked_sample_for_infinity_values() {
    let dir = tempfile::tempdir().expect("test directory");
    let input = infinity_parquet(dir.path());
    let inspection = inspect(&input, None).expect("inspect must survive out-of-range values");

    assert_eq!(inspection.row_count, Some(2));
    let names: Vec<_> = inspection.columns.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names, ["id", "valid_to", "ends_on"]);
    for column in &inspection.columns {
        assert_eq!(column.stats.null_count, Some(0), "{}", column.name);
    }
    assert_eq!(
        inspection.sample[0][1].as_deref(),
        Some(format!("{}{INFINITY_MARKER}", i64::MAX).as_str())
    );
    assert_eq!(
        inspection.sample[0][2].as_deref(),
        Some(format!("{}{INFINITY_MARKER}", i32::MAX).as_str())
    );
    assert_eq!(
        inspection.sample[1][1].as_deref(),
        Some("2024-01-01T00:00:00")
    );
    assert_eq!(inspection.sample[1][2].as_deref(), Some("2024-01-01"));
}

fn extreme_texts(
    inspection: &iqleb_core::Inspection,
    column: usize,
) -> (Option<&str>, Option<&str>) {
    let stats = &inspection.columns[column].stats;
    (stats.min.as_deref(), stats.max.as_deref())
}

fn assert_marked_extremes(inspection: &iqleb_core::Inspection) {
    assert_eq!(
        extreme_texts(inspection, 1),
        (
            Some("2024-01-01T00:00:00"),
            Some(format!("{}{INFINITY_MARKER}", i64::MAX).as_str())
        )
    );
    assert_eq!(
        extreme_texts(inspection, 2),
        (
            Some("2024-01-01"),
            Some(format!("{}{INFINITY_MARKER}", i32::MAX).as_str())
        )
    );
    let json = serde_json::to_value(&inspection.columns[1].stats).expect("serialize stats");
    assert_eq!(
        json["max"],
        format!("{}{INFINITY_MARKER}", i64::MAX).as_str()
    );
}

#[test]
fn inspect_marks_an_out_of_range_maximum_on_the_scan_path() {
    let dir = tempfile::tempdir().expect("test directory");
    let batch = infinity_batch(
        vec![Some(IN_RANGE_US), Some(i64::MAX)],
        vec![Some(IN_RANGE_DAY), Some(i32::MAX)],
    );
    let input = fixture(dir.path(), Binary::Arrow, &[batch]);
    let inspection = inspect(&input, None).expect("inspect must survive out-of-range values");
    assert_eq!(inspection.stats_scope.source, StatsSource::Scan);
    assert_marked_extremes(&inspection);
}

#[test]
fn inspect_marks_an_out_of_range_maximum_on_the_parquet_footer_path() {
    let dir = tempfile::tempdir().expect("test directory");
    let input = infinity_parquet(dir.path());
    let inspection = inspect(&input, None).expect("inspect must survive out-of-range values");
    assert_eq!(inspection.stats_scope.source, StatsSource::Metadata);
    assert_marked_extremes(&inspection);
}

#[test]
fn inspect_marks_an_out_of_range_minimum() {
    let dir = tempfile::tempdir().expect("test directory");
    let batch = infinity_batch(
        vec![Some(i64::MIN), Some(IN_RANGE_US)],
        vec![Some(i32::MIN), Some(IN_RANGE_DAY)],
    );
    let input = fixture(dir.path(), Binary::Arrow, &[batch]);
    let inspection = inspect(&input, None).expect("inspect must survive out-of-range values");
    assert_eq!(
        extreme_texts(&inspection, 1),
        (
            Some(format!("{}{INFINITY_MARKER}", i64::MIN).as_str()),
            Some("2024-01-01T00:00:00")
        )
    );
    assert_eq!(
        extreme_texts(&inspection, 2),
        (
            Some(format!("{}{INFINITY_MARKER}", i32::MIN).as_str()),
            Some("2024-01-01")
        )
    );
}

#[test]
fn inspect_leaves_in_range_extremes_unmarked() {
    for kind in [Binary::Arrow, Binary::Parquet] {
        let dir = tempfile::tempdir().expect("test directory");
        let batch = infinity_batch(
            vec![Some(0), Some(IN_RANGE_US)],
            vec![Some(0), Some(IN_RANGE_DAY)],
        );
        let input = fixture(dir.path(), kind, &[batch]);
        let inspection = inspect(&input, None).expect("inspect in-range values");
        assert_eq!(
            extreme_texts(&inspection, 1),
            (Some("1970-01-01T00:00:00"), Some("2024-01-01T00:00:00"))
        );
        assert_eq!(
            extreme_texts(&inspection, 2),
            (Some("1970-01-01"), Some("2024-01-01"))
        );
    }
}

#[test]
fn delimited_outputs_refuse_infinity_values_naming_the_column() {
    for to in delimited_formats() {
        let dir = tempfile::tempdir().expect("test directory");
        let input = infinity_parquet(dir.path());
        let input_display = input.display().to_string();
        let output = dir.path().join(format!("out.{}", to.extension()));
        let error = convert(&input, &output, &options_for(to), |_| {})
            .expect_err("out-of-range values must be refused");
        assert_temporal_error(
            &error,
            &input_display,
            "valid_to",
            "Timestamp(Microsecond)",
            i64::MAX,
        );
        assert!(!output.exists(), "{to}: no output may be left behind");
    }
}

#[test]
fn delimited_outputs_refuse_a_later_batch_out_of_range_date_naming_the_column() {
    for to in delimited_formats() {
        let batches = [
            infinity_batch(vec![Some(IN_RANGE_US)], vec![Some(IN_RANGE_DAY)]),
            infinity_batch(vec![Some(IN_RANGE_US)], vec![Some(i32::MAX)]),
        ];
        let (error, path) = refusal(&batches, to);
        assert_temporal_error(&error, &path, "ends_on", "Date32", i32::MAX);
    }
}

#[test]
fn delimited_outputs_refuse_the_chrono_boundary_values() {
    let max_day = (chrono::NaiveDate::MAX - chrono::NaiveDate::from_ymd_opt(1970, 1, 1).unwrap())
        .num_days() as i32;
    let max_us = chrono::NaiveDateTime::MAX.and_utc().timestamp_micros();
    let batch = temporal_batch(vec![Some(max_day)], vec![Some(max_us)]);
    for to in delimited_formats() {
        let (error, path) = refusal(std::slice::from_ref(&batch), to);
        assert_temporal_error(&error, &path, "date", "Date32", max_day);
    }
}
