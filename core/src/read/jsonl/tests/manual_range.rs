use arrow::array::RecordBatch;
use arrow::datatypes::SchemaRef;
use std::path::Path;

use super::super::arrow_stream::{decode_json_stream, read_error};
use super::super::manual_range::decode_manual_range;
use super::super::text_parallel;
use super::lines::open_complete;
use crate::read::guard::Budget;
use crate::read::json::NestedLedger;
use crate::types::UiType;
use crate::IqlebError;

fn one_string_column_schema() -> (SchemaRef, Vec<String>, Vec<UiType>) {
    use arrow::datatypes::{DataType, Field, Schema};
    use std::sync::Arc;

    (
        Arc::new(Schema::new(vec![Field::new("a", DataType::Utf8, true)])),
        vec!["a".to_string()],
        vec![UiType::String],
    )
}

fn decode_strings(
    path: &Path,
    limit: u64,
    lines_before: usize,
) -> Vec<Result<RecordBatch, IqlebError>> {
    let file_len = std::fs::metadata(path).unwrap().len();
    let (schema, names, ui_types) = one_string_column_schema();
    decode_manual_range(
        path,
        &schema,
        &names,
        &ui_types,
        &Budget::new(path, limit),
        (0, file_len, lines_before),
        text_parallel::range_reader(path, 0, file_len),
    )
}

#[test]
fn decode_manual_range_refuses_oversized_retained_chunks() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("batch-budget.jsonl");
    let big = "x".repeat(200_000);
    let mut text = String::new();
    for i in 0..100 {
        text.push_str(&format!("{{\"a\":\"{big}{i}\"}}\n"));
    }
    std::fs::write(&path, &text).unwrap();

    let out = decode_strings(&path, u64::MAX, 0);
    assert_eq!(out.len(), 1);
    let error = out[0].as_ref().unwrap_err();
    assert_eq!(error.kind(), "needs-memory");
    assert!(error.to_string().contains("decoded text chunk"));

    let source = open_complete(&path).unwrap();
    let total_rows: usize = source.batches.map(|b| b.unwrap().num_rows()).sum();
    assert_eq!(total_rows, 100);
}

#[test]
fn decode_manual_range_keeps_one_batch_comfortably_under_the_byte_budget() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("small-batch.jsonl");
    let mut text = String::new();
    for i in 0..100 {
        text.push_str(&format!("{{\"a\":\"row-{i}\"}}\n"));
    }
    std::fs::write(&path, &text).unwrap();

    let out = decode_strings(&path, u64::MAX, 0);
    assert_eq!(
        out.len(),
        1,
        "well under the byte budget must stay in one batch"
    );
    assert_eq!(out[0].as_ref().unwrap().num_rows(), 100);
}

#[test]
fn a_cut_with_no_whole_record_before_it_does_not_end_the_batches() {
    use arrow::datatypes::{DataType, Field, Schema};
    use std::sync::Arc;

    let schema: SchemaRef = Arc::new(Schema::new(vec![Field::new("a", DataType::Int64, true)]));
    let path = Path::new("cut.jsonl");
    for cut in [0, 3, 8] {
        let batches = decode_json_stream(
            std::io::Cursor::new(b"{\"a\":1}\n{\"a\":2}\n{\"a\":3}\n".to_vec()),
            schema.clone(),
            NestedLedger::new(Budget::for_conversion(path)).bounded_to(&schema),
            cut,
            move |e| IqlebError::io(path, e),
            move |e| read_error(path, e),
        )
        .unwrap();
        let rows: usize = batches.map(|batch| batch.unwrap().num_rows()).sum();
        assert_eq!(rows, 3, "cut at byte {cut}");
    }
}

#[test]
fn decode_manual_range_numbers_lines_from_the_lines_before_it() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("range.jsonl");
    std::fs::write(&path, "{\"a\":\"x\"}\n{\"a\" 3}\n").unwrap();

    let out = decode_strings(&path, u64::MAX, 41);
    let message = out.into_iter().find_map(Result::err).unwrap().to_string();
    assert!(
        message.ends_with("the line is damaged or not valid JSON at line 43, col 6"),
        "{message}"
    );
}

#[test]
fn decode_manual_range_gives_back_the_charge_of_each_batch() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("nested-batches.jsonl");
    let (schema, _, _) = one_string_column_schema();
    let batch_rows = text_parallel::decode_batch_rows(&schema);
    let chain = format!("{}{}", "[".repeat(16), "]".repeat(16));
    let row = format!("{{\"a\":[{chain},{chain}]}}\n");
    let per_row = 2 * (64 + 15 * 168);
    let text = row.repeat(batch_rows * 3 + 1);
    std::fs::write(&path, &text).unwrap();

    let out = decode_strings(&path, (batch_rows * per_row * 3 / 2) as u64, 0);
    let rows: usize = out
        .iter()
        .map(|batch| batch.as_ref().unwrap().num_rows())
        .sum();
    assert_eq!(rows, batch_rows * 3 + 1);
}
