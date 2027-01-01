use crate::common::nested_floats::floats;
use crate::common::options::options_for;
use arrow::array::{ArrayRef, RecordBatch};
use arrow::ipc::writer::FileWriter;
use iqleb_core::{convert, ConvertReport, NoteKind, OutputFormat};
use std::fs::File;
use std::path::Path;

fn to_xlsx(dir: &Path, batches: &[Vec<(&str, ArrayRef)>]) -> ConvertReport {
    let input = dir.join("in.arrow");
    let first = RecordBatch::try_from_iter(batches[0].clone()).unwrap();
    let mut writer = FileWriter::try_new(File::create(&input).unwrap(), &first.schema()).unwrap();
    for columns in batches {
        writer
            .write(&RecordBatch::try_from_iter(columns.clone()).unwrap())
            .unwrap();
    }
    writer.finish().unwrap();
    let options = options_for(OutputFormat::Xlsx);
    convert(&input, &dir.join("out.xlsx"), &options, |_| {}).unwrap()
}

fn non_finite_details(report: &ConvertReport) -> Vec<(Vec<String>, Option<u64>)> {
    report
        .note_details
        .iter()
        .filter(|d| d.kind == NoteKind::NonFiniteEmptied)
        .map(|d| (d.columns.clone(), d.count))
        .collect()
}

fn read_back_jsonl(dir: &Path) -> Vec<String> {
    let options = options_for(OutputFormat::Jsonl);
    let out = dir.join("back.jsonl");
    convert(&dir.join("out.xlsx"), &out, &options, |_| {}).unwrap();
    std::fs::read_to_string(out)
        .unwrap()
        .lines()
        .map(str::to_string)
        .collect()
}

#[test]
fn non_finite_floats_are_reported_and_keep_the_column_numeric_on_read_back() {
    let dir = tempfile::tempdir().unwrap();
    let report = to_xlsx(
        dir.path(),
        &[vec![(
            "x",
            floats(vec![
                Some(1.5),
                Some(f64::NAN),
                Some(f64::INFINITY),
                Some(f64::NEG_INFINITY),
                Some(2.5),
            ]),
        )]],
    );
    assert_eq!(
        non_finite_details(&report),
        [(vec!["x".to_string()], Some(3))]
    );
    assert_eq!(report.note_details.len(), 1, "{:?}", report.note_details);
    assert_eq!(report.notes.len(), 1, "{:?}", report.notes);
    assert!(report.notes[0].contains("'x' (3)"), "{:?}", report.notes);
    assert_eq!(
        read_back_jsonl(dir.path()),
        [
            r#"{"x":1.5}"#,
            r#"{"x":null}"#,
            r#"{"x":null}"#,
            r#"{"x":null}"#,
            r#"{"x":2.5}"#,
        ]
    );
}

#[test]
fn non_finite_floats_in_later_batches_are_counted_per_column() {
    let dir = tempfile::tempdir().unwrap();
    let report = to_xlsx(
        dir.path(),
        &[
            vec![
                ("a", floats(vec![Some(1.0), Some(f64::NAN), None])),
                ("b", floats(vec![Some(1.0), Some(2.0), None])),
            ],
            vec![
                ("a", floats(vec![Some(f64::INFINITY), None, None])),
                ("b", floats(vec![Some(f64::NEG_INFINITY), Some(3.0), None])),
            ],
        ],
    );
    assert_eq!(
        non_finite_details(&report),
        [(vec!["a".to_string(), "b".to_string()], Some(3))]
    );
    assert!(
        report.notes[0].contains("'a' (2), 'b' (1)"),
        "{:?}",
        report.notes
    );
}

#[test]
fn finite_floats_negative_zero_and_subnormals_add_no_note() {
    let dir = tempfile::tempdir().unwrap();
    let report = to_xlsx(
        dir.path(),
        &[vec![(
            "x",
            floats(vec![
                Some(1.5),
                Some(-0.0),
                Some(f64::MIN_POSITIVE / 2.0),
                Some(f64::MAX),
                None,
            ]),
        )]],
    );
    assert!(
        non_finite_details(&report).is_empty(),
        "{:?}",
        report.note_details
    );
    assert!(report.notes.is_empty(), "{:?}", report.notes);
    assert_eq!(read_back_jsonl(dir.path())[1], r#"{"x":-0.0}"#);
}
