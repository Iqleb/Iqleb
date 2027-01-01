use crate::common::ipc_file::ipc_file;
use crate::common::parquet_footer::parquet_bytes;
use arrow::array::{ArrayRef, RecordBatch, RecordBatchOptions};
use arrow::datatypes::Schema;
use iqleb_core::{convert, inspect, ConvertOptions, IqlebError, OutputFormat};
use std::path::{Path, PathBuf};
use std::sync::Arc;

fn zero_column_batch(rows: usize) -> RecordBatch {
    RecordBatch::try_new_with_options(
        Arc::new(Schema::empty()),
        Vec::<ArrayRef>::new(),
        &RecordBatchOptions::new().with_row_count(Some(rows)),
    )
    .unwrap()
}

fn zero_column_arrow(dir: &Path) -> PathBuf {
    let path = dir.join("zero.arrow");
    let batch = zero_column_batch(2);
    std::fs::write(&path, ipc_file(&batch)).unwrap();
    path
}

fn zero_column_parquet(dir: &Path) -> PathBuf {
    let path = dir.join("zero.parquet");
    let batch = zero_column_batch(0);
    std::fs::write(&path, parquet_bytes(&batch, None)).unwrap();
    path
}

fn assert_refused_as_empty_input(input: &Path) {
    let output = input.with_extension("csv");
    let options = ConvertOptions {
        to: OutputFormat::Csv,
        ..Default::default()
    };
    let error = convert(input, &output, &options, |_| {}).unwrap_err();
    assert!(matches!(error, IqlebError::EmptyInput { .. }), "{error:?}");
    assert!(!output.exists());
    let error = inspect(input, None).unwrap_err();
    assert!(matches!(error, IqlebError::EmptyInput { .. }), "{error:?}");
}

#[test]
fn zero_column_arrow_is_refused_as_empty_input() {
    let dir = tempfile::tempdir().unwrap();
    assert_refused_as_empty_input(&zero_column_arrow(dir.path()));
}

#[test]
fn zero_column_parquet_is_refused_as_empty_input() {
    let dir = tempfile::tempdir().unwrap();
    assert_refused_as_empty_input(&zero_column_parquet(dir.path()));
}
