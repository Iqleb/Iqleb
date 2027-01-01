use arrow::array::RecordBatch;
use arrow::datatypes::SchemaRef;
use std::path::Path;

use super::super::arrow_stream::decode_flat_range;
use super::super::text_parallel;
use super::lines::open_complete;
use crate::read::guard::Budget;
use crate::IqlebError;

const SNAPSHOT_ROWS: i64 = 60_000;

fn snapshot_schema() -> SchemaRef {
    use arrow::datatypes::{DataType, Field, Schema};
    std::sync::Arc::new(Schema::new(vec![
        Field::new("a", DataType::Int64, true),
        Field::new("b", DataType::Utf8, true),
    ]))
}

fn snapshot_jsonl(dir: &Path) -> (std::path::PathBuf, text_parallel::ParallelPlan) {
    let path = dir.join("snapshot.jsonl");
    let pad = "x".repeat(150);
    let mut content = String::new();
    for i in 0..SNAPSHOT_ROWS {
        content.push_str(&format!("{{\"a\":{i},\"b\":\"{pad}\"}}\n"));
    }
    std::fs::write(&path, content).unwrap();
    let plan = text_parallel::plan_capped(
        &path,
        false,
        None,
        0,
        text_parallel::json_chunk_records(&snapshot_schema()),
    )
    .unwrap()
    .expect("parallel plan");
    assert!(plan.ranges.len() > 4);
    (path, plan)
}

fn run_snapshot(
    path: &Path,
    plan: text_parallel::ParallelPlan,
) -> Vec<Result<RecordBatch, IqlebError>> {
    let path = path.to_path_buf();
    let schema = snapshot_schema();
    let (batches, _) = text_parallel::run_chunks(plan, move |_, reader| {
        decode_flat_range(&path, &schema, &Budget::for_conversion(&path), reader)
    });
    batches.collect()
}

fn snapshot_sum(results: Vec<Result<RecordBatch, IqlebError>>) -> (usize, i64) {
    use arrow::array::Int64Array;
    let mut rows = 0;
    let mut sum = 0;
    for batch in results {
        let batch = batch.unwrap();
        let column = batch
            .column(0)
            .as_any()
            .downcast_ref::<Int64Array>()
            .unwrap();
        rows += batch.num_rows();
        sum += column.iter().map(Option::unwrap).sum::<i64>();
    }
    (rows, sum)
}

#[test]
fn a_planned_jsonl_replaced_by_rename_converts_the_original_file() {
    let dir = tempfile::tempdir().unwrap();
    let (path, plan) = snapshot_jsonl(dir.path());
    let replacement = dir.path().join("replacement.jsonl");
    std::fs::write(&replacement, "{\"a\":1,\"b\":\"t\"}\n").unwrap();
    std::fs::rename(&replacement, &path).unwrap();
    assert_eq!(
        snapshot_sum(run_snapshot(&path, plan)),
        (
            SNAPSHOT_ROWS as usize,
            SNAPSHOT_ROWS * (SNAPSHOT_ROWS - 1) / 2
        )
    );
}

#[test]
fn a_planned_jsonl_with_appended_data_converts_only_the_planned_prefix() {
    use std::io::Write as _;
    let dir = tempfile::tempdir().unwrap();
    let (path, plan) = snapshot_jsonl(dir.path());
    std::fs::OpenOptions::new()
        .append(true)
        .open(&path)
        .unwrap()
        .write_all(b"{\"a\":7,\"b\":\"appended\"}\n")
        .unwrap();
    assert_eq!(
        snapshot_sum(run_snapshot(&path, plan)),
        (
            SNAPSHOT_ROWS as usize,
            SNAPSHOT_ROWS * (SNAPSHOT_ROWS - 1) / 2
        )
    );
}

#[test]
fn a_planned_jsonl_truncated_in_place_fails_naming_the_file() {
    let dir = tempfile::tempdir().unwrap();
    let (path, plan) = snapshot_jsonl(dir.path());
    let len = std::fs::metadata(&path).unwrap().len();
    std::fs::OpenOptions::new()
        .write(true)
        .open(&path)
        .unwrap()
        .set_len(len / 2)
        .unwrap();
    let error = run_snapshot(&path, plan)
        .into_iter()
        .find_map(Result::err)
        .expect("a truncated input must fail");
    let message = error.to_string();
    assert!(message.contains("snapshot.jsonl"), "{message}");
    assert!(
        message.contains("changed while it was being read"),
        "{message}"
    );
}

#[test]
fn a_jsonl_replaced_between_the_stamp_and_the_plan_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("stamped.jsonl");
    std::fs::write(&path, "{\"a\":1}\n").unwrap();
    let (hooked, replacement) = (path.clone(), dir.path().join("replacement.jsonl"));
    text_parallel::AFTER_STAMP.with(|hook| {
        *hook.borrow_mut() = Some(Box::new(move || {
            std::fs::write(&replacement, "{\"a\":1}\n").unwrap();
            std::fs::rename(&replacement, &hooked).unwrap();
        }));
    });
    let message = match open_complete(&path) {
        Ok(_) => panic!("a changed input must be refused"),
        Err(error) => error.to_string(),
    };
    assert!(message.contains("stamped.jsonl"), "{message}");
    assert!(
        message.contains("changed while it was being read"),
        "{message}"
    );
}
