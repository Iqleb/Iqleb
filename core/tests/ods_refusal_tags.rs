use crate::common::error_fields::tag;
use crate::common::ipc_file::ipc_file;
use crate::common::options::options_for;
use arrow::array::{ArrayRef, Date32Array};
use arrow::record_batch::RecordBatch;
use iqleb_core::{convert, IqlebError, OutputFormat};
use std::path::Path;
use std::sync::Arc;

fn to_ods(input: &Path, dir: &Path) -> IqlebError {
    let options = options_for(OutputFormat::Ods);
    convert(input, &dir.join("o.ods"), &options, |_| {}).expect_err("must be refused")
}

#[test]
fn more_columns_than_a_sheet_holds_is_tagged_as_ours() {
    let dir = tempfile::tempdir().unwrap();
    let header: Vec<String> = (0..16_385).map(|n| format!("c{n}")).collect();
    let input = dir.path().join("t.csv");
    std::fs::write(&input, format!("{}\n", header.join(","))).unwrap();
    let error = to_ods(&input, dir.path());
    assert!(error.to_string().contains("16,384 columns"), "{error}");
    assert_eq!(
        tag(&error).as_deref(),
        Some("ods-output-too-large"),
        "{error}"
    );
}

#[test]
fn a_character_content_cannot_hold_is_tagged_as_ours() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("t.jsonl");
    std::fs::write(&input, "{\"s\":\"a\\u000bb\"}\n").unwrap();
    let error = to_ods(&input, dir.path());
    assert!(error.to_string().contains("U+000B"), "{error}");
    assert_eq!(tag(&error).as_deref(), Some("ods-refused"), "{error}");
}

#[test]
fn a_date_outside_the_supported_years_is_tagged_as_ours() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("t.arrow");
    let column = Arc::new(Date32Array::from(vec![3_000_000])) as ArrayRef;
    let batch = RecordBatch::try_from_iter(vec![("d", column)]).unwrap();
    std::fs::write(&input, ipc_file(&batch)).unwrap();
    let error = to_ods(&input, dir.path());
    assert!(error.to_string().contains("9999-12-31"), "{error}");
    assert_eq!(tag(&error).as_deref(), Some("ods-refused"), "{error}");
}
