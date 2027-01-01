pub(super) use crate::common::arrow_fixtures::{parquet_batch as parquet_output, write_parquet};
use crate::common::ipc_file::ipc_file;
use crate::common::options::options_for;
use arrow::array::{ArrayRef, RecordBatch, TimestampMicrosecondArray, TimestampNanosecondArray};
use arrow::datatypes::DataType;
use iqleb_core::{convert, ConvertReport, NoteDetail, NoteKind, OutputFormat};
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub(super) fn batch(columns: Vec<(&str, ArrayRef)>) -> RecordBatch {
    RecordBatch::try_from_iter(columns).unwrap()
}

pub(super) fn write_arrow(path: &Path, batch: &RecordBatch) {
    std::fs::write(path, ipc_file(batch)).unwrap();
}

pub(super) fn convert_report(input: &Path, to: OutputFormat) -> (ConvertReport, PathBuf) {
    let output = input.with_file_name(format!("out.{}", to.extension()));
    let options = options_for(to);
    let report = convert(input, &output, &options, |_| {}).expect("conversion should succeed");
    (report, output)
}

pub(super) fn type_of(batch: &RecordBatch, column: &str) -> DataType {
    batch
        .schema()
        .field_with_name(column)
        .unwrap()
        .data_type()
        .clone()
}

pub(super) fn assert_type_note(report: &ConvertReport, text: &str, columns: &[&str]) {
    assert_notes(report, &[(NoteKind::TypeNormalized, text, columns)]);
}

pub(super) fn assert_notes(report: &ConvertReport, expected: &[(NoteKind, &str, &[&str])]) {
    let texts: Vec<&str> = expected.iter().map(|(_, text, _)| *text).collect();
    assert_eq!(report.notes, texts, "{:?}", report.notes);
    let details: Vec<NoteDetail> = expected
        .iter()
        .map(|(kind, _, columns)| NoteDetail {
            columns: columns.iter().map(|c| c.to_string()).collect(),
            ..NoteDetail::new(*kind)
        })
        .collect();
    assert_eq!(report.note_details, details);
}

pub(super) fn typed_timestamps(dir: &Path) -> PathBuf {
    let path = dir.join("tz.parquet");
    write_parquet(
        &path,
        &batch(vec![
            (
                "ts_ns",
                Arc::new(TimestampNanosecondArray::from(vec![
                    -1,
                    1_695_463_200_000_000_000,
                ])),
            ),
            (
                "ny",
                Arc::new(
                    TimestampMicrosecondArray::from(vec![0, 1_695_463_200_000_000])
                        .with_timezone("America/New_York"),
                ),
            ),
        ]),
    );
    path
}
