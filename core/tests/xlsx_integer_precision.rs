use crate::common::options::options_for;
use arrow::array::{ArrayRef, Int64Array, RecordBatch, UInt64Array};
use arrow::ipc::writer::FileWriter;
use iqleb_core::{convert, ConvertReport, NoteKind, OutputFormat};
use std::fs::File;
use std::path::Path;
use std::sync::Arc;

const TWO_POW_53: i64 = 9_007_199_254_740_992;
const LONGEST_NUMBER: i64 = 999_999_999_999_999;

fn write_arrow(path: &Path, batches: &[Vec<(&str, ArrayRef)>]) {
    let first = RecordBatch::try_from_iter(batches[0].clone()).unwrap();
    let mut writer = FileWriter::try_new(File::create(path).unwrap(), &first.schema()).unwrap();
    for columns in batches {
        writer
            .write(&RecordBatch::try_from_iter(columns.clone()).unwrap())
            .unwrap();
    }
    writer.finish().unwrap();
}

fn to_xlsx(dir: &Path, batches: &[Vec<(&str, ArrayRef)>]) -> ConvertReport {
    let input = dir.join("in.arrow");
    write_arrow(&input, batches);
    let options = options_for(OutputFormat::Xlsx);
    convert(&input, &dir.join("out.xlsx"), &options, |_| {}).unwrap()
}

fn ints(values: Vec<Option<i64>>) -> ArrayRef {
    Arc::new(Int64Array::from(values))
}

fn uints(values: Vec<Option<u64>>) -> ArrayRef {
    Arc::new(UInt64Array::from(values))
}

fn text_details(report: &ConvertReport) -> Vec<(Vec<String>, Option<u64>)> {
    report
        .note_details
        .iter()
        .filter(|d| d.kind == NoteKind::NumbersAsText)
        .map(|d| (d.columns.clone(), d.count))
        .collect()
}

#[test]
fn long_signed_integers_are_reported_with_column_and_count() {
    let dir = tempfile::tempdir().unwrap();
    let report = to_xlsx(
        dir.path(),
        &[vec![(
            "v",
            ints(vec![
                Some(TWO_POW_53 + 1),
                Some(TWO_POW_53),
                Some(-TWO_POW_53 - 1),
                None,
            ]),
        )]],
    );
    assert_eq!(text_details(&report), [(vec!["v".to_string()], Some(3))]);
    assert_eq!(report.notes.len(), 1, "{:?}", report.notes);
    assert!(report.notes[0].contains("'v'"), "{:?}", report.notes);
}

#[test]
fn unsigned_and_extreme_integers_are_reported() {
    let dir = tempfile::tempdir().unwrap();
    let report = to_xlsx(
        dir.path(),
        &[vec![
            ("u", uints(vec![Some(u64::MAX), Some(1), None])),
            ("i", ints(vec![Some(i64::MAX), Some(i64::MIN), Some(7)])),
        ]],
    );
    assert_eq!(
        text_details(&report),
        [(vec!["u".to_string(), "i".to_string()], Some(3))]
    );
}

#[test]
fn a_long_value_in_a_later_batch_is_reported() {
    let dir = tempfile::tempdir().unwrap();
    let report = to_xlsx(
        dir.path(),
        &[
            vec![("v", ints(vec![Some(1), Some(2)]))],
            vec![("v", ints(vec![Some(3), Some(TWO_POW_53 + 3)]))],
        ],
    );
    assert_eq!(text_details(&report), [(vec!["v".to_string()], Some(1))]);
}

#[test]
fn integers_of_at_most_fifteen_digits_are_not_reported() {
    let dir = tempfile::tempdir().unwrap();
    let report = to_xlsx(
        dir.path(),
        &[vec![
            (
                "v",
                ints(vec![
                    Some(LONGEST_NUMBER),
                    Some(-LONGEST_NUMBER),
                    Some(0),
                    None,
                ]),
            ),
            (
                "u",
                uints(vec![Some(LONGEST_NUMBER as u64), Some(0), None, Some(1)]),
            ),
        ]],
    );
    assert!(
        text_details(&report).is_empty(),
        "{:?}",
        report.note_details
    );
    assert!(report.notes.is_empty(), "{:?}", report.notes);
}
