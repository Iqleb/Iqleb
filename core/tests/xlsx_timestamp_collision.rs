use crate::common::options::options_for;
use arrow::array::{ArrayRef, RecordBatch, TimestampMicrosecondArray};
use arrow::ipc::writer::FileWriter;
use chrono::NaiveDateTime;
use iqleb_core::{convert, ConvertReport, NoteKind, OutputFormat};
use std::fs::File;
use std::path::Path;
use std::sync::Arc;

fn us_of(literal: &str) -> i64 {
    NaiveDateTime::parse_from_str(literal, "%Y-%m-%dT%H:%M:%S%.f")
        .unwrap()
        .and_utc()
        .timestamp_micros()
}

fn column(values: &[Option<&str>]) -> ArrayRef {
    Arc::new(TimestampMicrosecondArray::from(
        values
            .iter()
            .map(|v| v.map(us_of))
            .collect::<Vec<Option<i64>>>(),
    ))
}

fn to_xlsx(dir: &Path, batches: &[Vec<Option<&str>>]) -> ConvertReport {
    let input = dir.join("in.arrow");
    let first = RecordBatch::try_from_iter([("at", column(&batches[0]))]).unwrap();
    let mut writer = FileWriter::try_new(File::create(&input).unwrap(), &first.schema()).unwrap();
    for values in batches {
        writer
            .write(&RecordBatch::try_from_iter([("at", column(values))]).unwrap())
            .unwrap();
    }
    writer.finish().unwrap();
    let options = options_for(OutputFormat::Xlsx);
    convert(&input, &dir.join("out.xlsx"), &options, |_| {}).unwrap()
}

fn collisions(report: &ConvertReport) -> Vec<(Vec<String>, Option<u64>)> {
    report
        .note_details
        .iter()
        .filter(|d| d.kind == NoteKind::TimestampPrecision)
        .map(|d| (d.columns.clone(), d.count))
        .collect()
}

fn reported(batches: &[Vec<Option<&str>>]) -> Vec<(Vec<String>, Option<u64>)> {
    let dir = tempfile::tempdir().unwrap();
    collisions(&to_xlsx(dir.path(), batches))
}

fn affected(count: u64) -> Vec<(Vec<String>, Option<u64>)> {
    vec![(vec!["at".to_string()], Some(count))]
}

#[test]
fn far_microsecond_timestamps_that_collapse_are_reported() {
    let report = reported(&[vec![
        Some("9999-01-01T00:00:00.000001"),
        Some("9999-01-01T00:00:00.000002"),
    ]]);
    assert_eq!(report, affected(2));
}

#[test]
fn contemporary_microseconds_whole_days_and_whole_seconds_add_no_note() {
    let report = reported(&[vec![
        Some("2024-01-01T00:00:00.000001"),
        Some("2024-01-01T00:00:00.000002"),
        Some("9999-01-01T00:00:00"),
        Some("1900-03-01T12:00:00"),
        None,
    ]]);
    assert!(report.is_empty(), "{report:?}");
}

#[test]
fn end_of_day_carry_is_reported() {
    let report = reported(&[vec![Some("9998-06-01T23:59:59.999999")]]);
    assert_eq!(report, affected(1));
}

#[test]
fn pre_epoch_offsets_are_reported_only_when_lossy() {
    let report = reported(&[vec![
        Some("1900-01-02T00:00:00.000001"),
        Some("1969-12-31T23:59:59.999999"),
        Some("9999-06-01T00:00:00.000003"),
    ]]);
    assert_eq!(report, affected(1));
}

#[test]
fn an_unsafe_timestamp_in_a_later_batch_is_counted_per_column() {
    let report = reported(&[
        vec![Some("2024-01-01T00:00:00.000001"), None],
        vec![Some("9999-01-01T00:00:00.000001")],
        vec![Some("9999-01-01T00:00:00.000002")],
    ]);
    assert_eq!(report, affected(2));
}

#[test]
fn the_precision_note_uses_single_spaces() {
    let dir = tempfile::tempdir().unwrap();
    let report = to_xlsx(
        dir.path(),
        &[vec![
            Some("9999-01-01T00:00:00.000001"),
            Some("9999-01-01T00:00:00.000002"),
        ]],
    );
    assert_eq!(
        report.notes,
        ["Rounded 2 timestamps to the nearest representable Excel date serial in 'at' (2) — a double-precision serial can't hold every microsecond at far dates, so distinct timestamps can be written as identical cells."]
    );
}

#[test]
fn a_whole_second_that_reads_back_off_beside_microseconds_is_reported() {
    for whole_second in ["2098-01-19T06:57:36", "8603-01-06T07:20:07"] {
        let report = reported(&[vec![Some(whole_second), Some("2024-01-01T00:00:00.123457")]]);
        assert_eq!(report, affected(1), "{whole_second}");
    }
}

#[test]
fn the_year_9999_whole_second_is_reported_beside_the_rounded_microsecond() {
    let report = reported(&[vec![
        Some("9999-12-31T23:59:59.999999"),
        Some("9999-12-31T23:59:59"),
        Some("9999-12-31T12:00:00"),
        Some("1900-01-01T00:00:00.000001"),
    ]]);
    assert_eq!(report, affected(2));
}

#[test]
fn whole_seconds_alone_add_no_note() {
    let report = reported(&[vec![
        Some("2098-01-19T06:57:36"),
        Some("8603-01-06T07:20:07"),
        Some("9999-12-31T23:59:59"),
    ]]);
    assert!(report.is_empty(), "{report:?}");
}
