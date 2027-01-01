use crate::common::write_file;
use iqleb_core::{
    convert, inspect_with, ColumnType, ConvertOptions, CsvOptions, NoteDetail, NoteKind,
    OutputFormat,
};
use std::fmt::Write as _;
use std::path::Path;

fn declared(columns: &[(&str, ColumnType)]) -> CsvOptions {
    CsvOptions {
        column_types: columns.iter().map(|(n, t)| (n.to_string(), *t)).collect(),
        ..Default::default()
    }
}

fn marker_file(dir: &Path, names: &[&str]) -> std::path::PathBuf {
    let ones = vec!["1"; names.len()].join(",");
    let markers = vec!["NA"; names.len()].join(",");
    write_file(
        dir,
        "markers.csv",
        format!("{}\n{ones}\n{markers}\n", names.join(",")),
    )
}

fn converted(input: &Path, csv: CsvOptions) -> Vec<NoteDetail> {
    let options = ConvertOptions {
        to: OutputFormat::Jsonl,
        csv,
        ..Default::default()
    };
    convert(input, &input.with_extension("jsonl"), &options, |_| {})
        .unwrap()
        .note_details
}

fn inspected(input: &Path, csv: CsvOptions) -> Vec<NoteDetail> {
    inspect_with(input, None, &csv).unwrap().note_details
}

fn columns_of(details: &[NoteDetail], kind: NoteKind) -> Vec<Vec<String>> {
    details
        .iter()
        .filter(|d| d.kind == kind)
        .map(|d| d.columns.clone())
        .collect()
}

fn names(list: &[&str]) -> Vec<Vec<String>> {
    list.iter().map(|n| vec![n.to_string()]).collect()
}

#[test]
fn a_column_declared_text_gets_no_marker_note() {
    let dir = tempfile::tempdir().unwrap();
    let input = marker_file(dir.path(), &["a", "b"]);
    let csv = declared(&[("a", ColumnType::Text)]);
    for details in [converted(&input, csv.clone()), inspected(&input, csv)] {
        assert_eq!(
            columns_of(&details, NoteKind::MissingMarkersAsText),
            names(&["b"])
        );
        assert!(columns_of(&details, NoteKind::DeclaredTypeFallback).is_empty());
    }
}

#[test]
fn a_failing_declared_column_keeps_only_its_fallback_note() {
    let dir = tempfile::tempdir().unwrap();
    let input = marker_file(dir.path(), &["a", "b"]);
    let csv = declared(&[("a", ColumnType::Int64)]);
    for details in [converted(&input, csv.clone()), inspected(&input, csv)] {
        assert_eq!(
            columns_of(&details, NoteKind::MissingMarkersAsText),
            names(&["b"])
        );
        assert_eq!(
            columns_of(&details, NoteKind::DeclaredTypeFallback),
            names(&["a"])
        );
    }
}

#[test]
fn declaring_every_column_leaves_no_marker_note() {
    let dir = tempfile::tempdir().unwrap();
    let input = marker_file(dir.path(), &["a", "b"]);
    let csv = declared(&[("a", ColumnType::Text), ("b", ColumnType::Float64)]);
    let details = converted(&input, csv);
    assert!(columns_of(&details, NoteKind::MissingMarkersAsText).is_empty());
    assert_eq!(
        columns_of(&details, NoteKind::DeclaredTypeFallback),
        names(&["b"])
    );
}

#[test]
fn undeclared_columns_keep_their_marker_notes() {
    let dir = tempfile::tempdir().unwrap();
    let input = marker_file(dir.path(), &["a", "b"]);
    let details = converted(&input, CsvOptions::default());
    assert_eq!(
        columns_of(&details, NoteKind::MissingMarkersAsText),
        names(&["a", "b"])
    );
}

#[test]
fn declared_columns_are_left_out_of_the_marker_summary() {
    let dir = tempfile::tempdir().unwrap();
    let all: Vec<String> = (0..9).map(|i| format!("c{i}")).collect();
    let refs: Vec<&str> = all.iter().map(String::as_str).collect();
    let input = marker_file(dir.path(), &refs);
    let csv = declared(&[("c0", ColumnType::Text), ("c8", ColumnType::Text)]);
    let details = converted(&input, csv);
    let summary: Vec<&NoteDetail> = details
        .iter()
        .filter(|d| d.kind == NoteKind::MissingMarkersAsText && d.count == Some(2))
        .collect();
    assert_eq!(summary.len(), 1, "{details:?}");
    assert_eq!(summary[0].columns, ["c6", "c7"]);
    assert_eq!(
        columns_of(&details, NoteKind::MissingMarkersAsText).len(),
        6
    );
}

#[test]
fn a_declared_column_is_left_out_of_the_late_marker_hint() {
    let mut text = String::from("a,b\n");
    for _ in 0..10_001 {
        text.push_str("1,1\n");
    }
    writeln!(text, "NA,NA").unwrap();
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "late.csv", text);
    let options = ConvertOptions {
        to: OutputFormat::Jsonl,
        csv: declared(&[("a", ColumnType::Int64)]),
        ..Default::default()
    };
    let report = convert(&input, &input.with_extension("jsonl"), &options, |_| {}).unwrap();
    let recovery = report
        .notes
        .iter()
        .find(|n| n.contains("inference sample"))
        .unwrap();
    assert!(recovery.contains("'NA' in column 'b'"), "{recovery}");
    assert!(!recovery.contains("column 'a'"), "{recovery}");
    assert_eq!(
        columns_of(&report.note_details, NoteKind::DeclaredTypeFallback),
        names(&["a"])
    );
}
