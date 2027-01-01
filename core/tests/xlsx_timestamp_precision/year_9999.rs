use super::support::*;
use crate::common::options::options_for;
use iqleb_core::{convert, ConvertReport, NoteKind, OutputFormat};

const LAST_EXCEL_SERIAL: f64 = 2_958_465.99999999;

fn written(literals: &[&str]) -> Vec<f64> {
    let dir = tempfile::tempdir().unwrap();
    let values: Vec<i64> = literals.iter().map(|l| us_of(l)).collect();
    serials_written(&write_xlsx(dir.path(), &values))
}

#[test]
fn the_last_millisecond_of_9999_is_written_unchanged() {
    let serials = written(&["9999-12-31T23:59:59.999"]);
    assert_eq!(
        serials,
        vec![oracle_serial(us_of("9999-12-31T23:59:59.999"))]
    );
    assert!(serials[0] <= LAST_EXCEL_SERIAL);
}

#[test]
fn a_microsecond_past_the_last_millisecond_stays_inside_excels_range() {
    let serials = written(&["9999-12-31T23:59:59.999001"]);
    assert_eq!(serials, written(&["9999-12-31T23:59:59.999"]));
}

#[test]
fn the_last_half_millisecond_of_9999_never_leaves_excels_range() {
    let last = written(&["9999-12-31T23:59:59.999"])[0];
    let serials = written(&[
        "9999-12-31T23:59:59.9995",
        "9999-12-31T23:59:59.9999",
        "9999-12-31T23:59:59.999999",
    ]);
    assert_eq!(serials, vec![last; 3]);
    assert!(serials.iter().all(|s| *s <= LAST_EXCEL_SERIAL));
}

fn report_of(literals: &[&str]) -> ConvertReport {
    let dir = tempfile::tempdir().unwrap();
    let values: Vec<i64> = literals.iter().map(|l| us_of(l)).collect();
    write_xlsx(dir.path(), &values);
    convert(
        &dir.path().join("seed.parquet"),
        &dir.path().join("again.xlsx"),
        &options_for(OutputFormat::Xlsx),
        |_| {},
    )
    .unwrap()
}

#[test]
fn clamped_timestamps_are_counted_in_the_precision_note() {
    let report = report_of(&["9999-12-31T23:59:59.999001", "9999-12-31T23:59:59.999999"]);
    let detail = report
        .note_details
        .iter()
        .find(|d| d.kind == NoteKind::TimestampPrecision)
        .expect("a precision note");
    assert_eq!(detail.count, Some(2));
    assert!(report
        .notes
        .iter()
        .any(|n| n.contains("9999-12-31 23:59:59.999")));
}

#[test]
fn the_last_millisecond_alone_adds_no_clamp_sentence() {
    let report = report_of(&["9999-12-31T23:59:59.999"]);
    assert!(!names_the_last_instant(&report.notes));
}

fn names_the_last_instant(notes: &[String]) -> bool {
    notes
        .iter()
        .any(|n| n.contains("the last instant Excel holds"))
}

#[test]
fn a_single_microsecond_past_the_last_millisecond_names_the_clamp() {
    assert!(names_the_last_instant(
        &report_of(&["9999-12-31T23:59:59.999001"]).notes
    ));
}

#[test]
fn a_clamped_timestamp_names_the_clamp_whatever_follows_it() {
    assert!(names_the_last_instant(
        &report_of(&["9999-12-31T23:59:59.999999", "2000-01-01T00:00:00.000001"]).notes
    ));
}
