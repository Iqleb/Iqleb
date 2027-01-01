use super::nested_non_finite_text_outputs::parquet_input;
use crate::common::nested_floats::{floats, nested_columns};
use arrow::array::{Float32Array, Int64Array};
use iqleb_core::{convert, ConvertOptions, ConvertReport, NoteKind, OutputFormat};
use std::path::Path;
use std::sync::Arc;

fn run(input: &Path, dir: &Path, to: OutputFormat, name: &str) -> (ConvertReport, String) {
    let out = dir.join(name);
    let options = ConvertOptions {
        to,
        ..Default::default()
    };
    let report = convert(input, &out, &options, |_| {}).unwrap();
    (report, std::fs::read_to_string(out).unwrap())
}

fn details(report: &ConvertReport) -> Vec<(Vec<String>, Option<u64>)> {
    report
        .note_details
        .iter()
        .filter(|d| d.kind == NoteKind::NonFiniteAsText)
        .map(|d| (d.columns.clone(), d.count))
        .collect()
}

#[test]
fn parquet_to_json_and_jsonl_report_non_finite_cells_per_column() {
    let dir = tempfile::tempdir().unwrap();
    let input = parquet_input(
        dir.path(),
        vec![
            (
                "x",
                floats(vec![Some(1.5), Some(f64::NAN), Some(f64::INFINITY), None]),
            ),
            (
                "y",
                floats(vec![Some(f64::NEG_INFINITY), Some(2.0), None, None]),
            ),
            ("clean", floats(vec![Some(1.0), Some(2.0), Some(3.0), None])),
            ("n", Arc::new(Int64Array::from(vec![1, 2, 3, 4]))),
        ],
    );
    for (to, name) in [
        (OutputFormat::Json, "out.json"),
        (OutputFormat::Jsonl, "out.jsonl"),
    ] {
        let (report, text) = run(&input, dir.path(), to, name);
        assert_eq!(
            details(&report),
            vec![(vec!["x".to_string(), "y".to_string()], Some(3))],
            "{:?}",
            report.note_details
        );
        assert_eq!(report.notes.len(), 1, "{:?}", report.notes);
        assert!(
            report.notes[0].contains("'x' (2), 'y' (1)"),
            "{:?}",
            report.notes
        );
        assert!(
            text.contains(r#""x":"NaN""#) && text.contains(r#""y":"-inf""#),
            "{text}"
        );
    }
}

#[test]
fn float32_non_finite_cells_are_counted() {
    let dir = tempfile::tempdir().unwrap();
    let input = parquet_input(
        dir.path(),
        vec![(
            "f",
            Arc::new(Float32Array::from(vec![f32::NAN, 1.0, f32::INFINITY])),
        )],
    );
    let (report, _) = run(&input, dir.path(), OutputFormat::Jsonl, "out.jsonl");
    assert_eq!(details(&report), vec![(vec!["f".to_string()], Some(2))]);
}

#[test]
fn finite_floats_add_no_note() {
    let dir = tempfile::tempdir().unwrap();
    let input = parquet_input(
        dir.path(),
        vec![("x", floats(vec![Some(1.5), None, Some(-0.0)]))],
    );
    for (to, name) in [
        (OutputFormat::Json, "out.json"),
        (OutputFormat::Jsonl, "out.jsonl"),
    ] {
        let (report, _) = run(&input, dir.path(), to, name);
        assert!(report.notes.is_empty(), "{:?}", report.notes);
        assert!(report.note_details.is_empty(), "{:?}", report.note_details);
    }
}

#[test]
fn nested_non_finite_cells_are_counted_per_top_level_column() {
    let dir = tempfile::tempdir().unwrap();
    let mut columns = nested_columns();
    columns.insert(
        0,
        (
            "top",
            floats(vec![Some(1.0), Some(f64::NAN), Some(f64::INFINITY), None]),
        ),
    );
    let input = parquet_input(dir.path(), columns);
    for (to, name) in [
        (OutputFormat::Json, "out.json"),
        (OutputFormat::Jsonl, "out.jsonl"),
    ] {
        let (report, _) = run(&input, dir.path(), to, name);
        assert_eq!(
            details(&report),
            vec![(
                ["top", "lst", "large", "fixed", "st", "map"]
                    .map(String::from)
                    .to_vec(),
                Some(2 + 2 + 2 + 3 + 2 + 2)
            )],
            "{:?}",
            report.note_details
        );
        let notes: Vec<_> = report
            .notes
            .iter()
            .filter(|note| note.contains("NaN or infinite"))
            .collect();
        assert_eq!(notes.len(), 1, "{:?}", report.notes);
        assert!(
            notes[0]
                .contains("'top' (2), 'lst' (2), 'large' (2), 'fixed' (3), 'st' (2), 'map' (2)"),
            "{:?}",
            report.notes
        );
    }
}

#[test]
fn nested_only_non_finite_cells_add_one_note() {
    let dir = tempfile::tempdir().unwrap();
    let input = parquet_input(dir.path(), nested_columns().into_iter().take(1).collect());
    let (report, text) = run(&input, dir.path(), OutputFormat::Jsonl, "out.jsonl");
    assert_eq!(details(&report), vec![(vec!["lst".to_string()], Some(2))]);
    assert!(text.contains(r#"["NaN",null]"#), "{text}");
}

#[test]
fn binary_outputs_report_non_finite_floats_without_a_reason_about_json() {
    let dir = tempfile::tempdir().unwrap();
    let input = parquet_input(dir.path(), vec![("x", floats(vec![Some(f64::NAN)]))]);
    for (to, name) in [
        (OutputFormat::Msgpack, "out.msgpack"),
        (OutputFormat::Bson, "out.bson"),
        (OutputFormat::Cbor, "out.cbor"),
    ] {
        let options = ConvertOptions {
            to,
            ..Default::default()
        };
        let report = convert(&input, &dir.path().join(name), &options, |_| {}).unwrap();
        assert_eq!(
            report.notes,
            ["Wrote 1 NaN or infinite float as the text \"NaN\", \"inf\" or \"-inf\" in 'x' (1) — a reader sees those columns as text."],
            "{name}"
        );
    }
}
