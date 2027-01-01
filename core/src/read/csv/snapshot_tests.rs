use arrow::array::RecordBatch;
use std::path::{Path, PathBuf};

use super::super::text_parallel;
use crate::format::{CsvOptions, InputFormat};
use crate::IqlebError;

use super::open;
use super::reader::decode_range;
use super::test_support::{first_column, no_padding, string_schema};

const SNAPSHOT_ROWS: usize = 50_000;

fn snapshot_csv(dir: &Path) -> (PathBuf, text_parallel::ParallelPlan) {
    let path = dir.join("snapshot.csv");
    let pad = "x".repeat(180);
    let mut content = String::from("id,pad\n");
    for i in 0..SNAPSHOT_ROWS {
        content.push_str(&format!("{i},{pad}\n"));
    }
    std::fs::write(&path, content).unwrap();
    let plan = text_parallel::plan_after(&path, true, Some(b','), 0)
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
    let schema = string_schema(2);
    let (batches, _) = text_parallel::run_chunks(plan, move |range, reader| {
        decode_range(
            &path,
            InputFormat::Csv,
            (&schema, &no_padding()),
            b',',
            range,
            reader,
        )
    });
    batches.collect()
}

fn snapshot_ids() -> Vec<String> {
    (0..SNAPSHOT_ROWS).map(|i| i.to_string()).collect()
}

#[test]
fn a_planned_csv_replaced_by_a_smaller_or_larger_file_converts_the_original_file() {
    for replaced in ["1,tiny\n".to_string(), "9,other\n".repeat(2_000_000)] {
        let dir = tempfile::tempdir().unwrap();
        let (path, plan) = snapshot_csv(dir.path());
        let replacement = dir.path().join("replacement.csv");
        std::fs::write(&replacement, format!("id,pad\n{replaced}")).unwrap();
        std::fs::rename(&replacement, &path).unwrap();
        let batches: Vec<RecordBatch> = run_snapshot(&path, plan)
            .into_iter()
            .map(Result::unwrap)
            .collect();
        assert_eq!(first_column(batches), snapshot_ids(), "{}", replaced.len());
    }
}

#[test]
fn a_planned_csv_with_appended_data_converts_only_the_planned_prefix() {
    use std::io::Write as _;
    let dir = tempfile::tempdir().unwrap();
    let (path, plan) = snapshot_csv(dir.path());
    std::fs::OpenOptions::new()
        .append(true)
        .open(&path)
        .unwrap()
        .write_all(b"99999999,appended\n")
        .unwrap();
    let batches: Vec<RecordBatch> = run_snapshot(&path, plan)
        .into_iter()
        .map(Result::unwrap)
        .collect();
    assert_eq!(first_column(batches), snapshot_ids());
}

#[test]
fn a_planned_csv_truncated_in_place_fails_naming_the_file() {
    let dir = tempfile::tempdir().unwrap();
    let (path, plan) = snapshot_csv(dir.path());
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
    assert!(message.contains("snapshot.csv"), "{message}");
    assert!(
        message.contains("changed while it was being read"),
        "{message}"
    );
}

#[test]
fn a_csv_extended_between_the_stamp_and_the_plan_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("stamped.csv");
    std::fs::write(&path, "a,b\n1,2\n").unwrap();
    let hooked = path.clone();
    text_parallel::AFTER_STAMP.with(|hook| {
        *hook.borrow_mut() = Some(Box::new(move || {
            std::fs::write(&hooked, "a,b\n1,2\n3,4\n").unwrap();
        }));
    });
    let message = match open(&path, InputFormat::Csv, &CsvOptions::default(), &[]) {
        Ok(_) => panic!("a changed input must be refused"),
        Err(error) => error.to_string(),
    };
    assert!(message.contains("stamped.csv"), "{message}");
    assert!(
        message.contains("changed while it was being read"),
        "{message}"
    );
}
