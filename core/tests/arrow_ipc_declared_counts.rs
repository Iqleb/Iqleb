#![cfg(target_os = "linux")]

use crate::common::arrow_fixtures::item;
use crate::common::ipc_file::ipc_file;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;

use arrow::array::{
    Array, ArrayRef, FixedSizeListArray, LargeListArray, LargeListViewArray, ListArray,
    ListViewArray, MapArray, NullArray, RecordBatch, StringArray, StructArray,
};
use arrow::buffer::{OffsetBuffer, ScalarBuffer};
use arrow::datatypes::{DataType, Field};
use iqleb_core::{convert, ConvertOptions, OutputFormat};

const ATTEMPT_ENV: &str = "IQLEB_ARROW_DECLARED_COUNTS_ATTEMPT";
const CHILD_ENV: &str = "IQLEB_ARROW_DECLARED_COUNTS_CHILD";
const LOWERED_BUDGET_MB: u64 = 256;

fn declared_lists(outer: usize, inner: usize) -> ArrayRef {
    let leaves: ArrayRef = Arc::new(NullArray::new(outer * inner));
    let middle: ArrayRef = Arc::new(ListArray::new(
        item(DataType::Null),
        OffsetBuffer::from_lengths(vec![inner; outer]),
        leaves,
        None,
    ));
    Arc::new(ListArray::new(
        item(middle.data_type().clone()),
        OffsetBuffer::from_lengths([outer]),
        middle,
        None,
    ))
}

fn write(dir: &Path, name: &str, column: ArrayRef) -> PathBuf {
    let batch = RecordBatch::try_from_iter([("v", column)]).unwrap();
    let path = dir.join(name);
    std::fs::write(&path, ipc_file(&batch)).unwrap();
    path
}

fn convert_error(input: &Path, to: OutputFormat) -> Result<(), iqleb_core::IqlebError> {
    let output = input.with_extension("out");
    let options = ConvertOptions {
        to,
        ..Default::default()
    };
    let result = convert(input, &output, &options, |_| {});
    let _ = std::fs::remove_file(&output);
    result.map(|_| ())
}

fn convert_kind(input: &Path, to: OutputFormat) -> Result<(), String> {
    convert_error(input, to).map_err(|e| e.kind().to_string())
}

fn attempt(input: &Path, budget_mb: u64) -> String {
    let output = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "arrow_ipc_declared_counts::attempt_child",
            "--nocapture",
        ])
        .env(ATTEMPT_ENV, input)
        .env("IQLEB_MEMORY_BUDGET_MB", budget_mb.to_string())
        .output()
        .unwrap();
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .find_map(|line| line.strip_prefix("RESULT:"))
        .unwrap_or_else(|| panic!("no result from the attempt: {output:?}"))
        .to_string()
}

fn in_child(budget_mb: Option<u64>) -> bool {
    if std::env::var(CHILD_ENV).is_ok() {
        return true;
    }
    let name = std::thread::current().name().unwrap().to_string();
    let mut command = Command::new(std::env::current_exe().unwrap());
    command
        .args(["--exact", &name, "--include-ignored", "--nocapture"])
        .env(CHILD_ENV, "1");
    if let Some(budget_mb) = budget_mb {
        command.env("IQLEB_MEMORY_BUDGET_MB", budget_mb.to_string());
    }
    let output = command.output().unwrap();
    assert!(
        crate::common::passed_one_test(&output),
        "child with budget {budget_mb:?} failed ({:?}):\n{}{}",
        output.status,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    false
}

fn assert_refused(dir: &Path) {
    let path = write(dir, "nested.arrow", declared_lists(1500, 2000));
    for to in [
        OutputFormat::Jsonl,
        OutputFormat::Csv,
        OutputFormat::Parquet,
    ] {
        assert_eq!(
            convert_kind(&path, to),
            Err("needs-memory".to_string()),
            "{to:?}"
        );
    }
}

#[test]
fn declared_nested_counts_are_refused_under_a_lowered_budget() {
    if !in_child(Some(LOWERED_BUDGET_MB)) {
        return;
    }
    assert_refused(tempfile::tempdir().unwrap().path());
}

#[test]
fn declared_nested_counts_are_refused_under_the_default_budget() {
    if !in_child(None) {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let path = write(dir.path(), "nested.arrow", declared_lists(20_000, 100_000));
    assert_eq!(
        convert_kind(&path, OutputFormat::Jsonl),
        Err("needs-memory".to_string())
    );
}

#[test]
fn nested_lists_of_a_modest_declared_count_still_convert() {
    if !in_child(Some(LOWERED_BUDGET_MB)) {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let path = write(dir.path(), "modest.arrow", declared_lists(100, 1000));
    for to in [
        OutputFormat::Jsonl,
        OutputFormat::Csv,
        OutputFormat::Parquet,
    ] {
        assert_eq!(convert_kind(&path, to), Ok(()), "{to:?}");
    }
}

#[test]
fn the_refusal_advises_a_budget_that_converts_the_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = write(dir.path(), "advice.arrow", declared_lists(1500, 1000));
    let refused = attempt(&path, 128);
    let advice: u64 = refused
        .split("IQLEB_MEMORY_BUDGET_MB to ")
        .nth(1)
        .and_then(|rest| rest.split(' ').next())
        .and_then(|value| value.parse().ok())
        .unwrap_or_else(|| panic!("no budget advice in: {refused}"));
    assert_eq!(attempt(&path, advice), "ok", "{refused}");
}

#[test]
fn attempt_child() {
    let Some(path) = std::env::var_os(ATTEMPT_ENV) else {
        return;
    };
    match convert_error(Path::new(&path), OutputFormat::Jsonl) {
        Ok(()) => println!("RESULT:ok"),
        Err(error) => println!("RESULT:{error}"),
    }
}

fn list_kinds(count: usize) -> Vec<(&'static str, ArrayRef)> {
    let leaves = || -> ArrayRef { Arc::new(NullArray::new(count)) };
    let empty_structs: ArrayRef = Arc::new(StructArray::new_empty_fields(count, None));
    let entries = StructArray::from(vec![
        (
            Arc::new(Field::new("keys", DataType::Utf8, false)),
            Arc::new(StringArray::from_iter_values(
                (0..count).map(|key| key.to_string()),
            )) as ArrayRef,
        ),
        (
            Arc::new(Field::new("values", DataType::Null, true)),
            leaves(),
        ),
    ]);
    vec![
        (
            "map",
            Arc::new(MapArray::new(
                Arc::new(Field::new("entries", entries.data_type().clone(), false)),
                OffsetBuffer::from_lengths([count]),
                entries,
                None,
                false,
            )),
        ),
        (
            "large-list-view",
            Arc::new(LargeListViewArray::new(
                item(DataType::Null),
                ScalarBuffer::from(vec![0_i64]),
                ScalarBuffer::from(vec![count as i64]),
                leaves(),
                None,
            )),
        ),
        (
            "list",
            Arc::new(ListArray::new(
                item(DataType::Null),
                OffsetBuffer::from_lengths([count]),
                leaves(),
                None,
            )),
        ),
        (
            "large-list",
            Arc::new(LargeListArray::new(
                item(DataType::Null),
                OffsetBuffer::from_lengths([count]),
                leaves(),
                None,
            )),
        ),
        (
            "fixed-size-list",
            Arc::new(FixedSizeListArray::new(
                item(DataType::Null),
                count as i32,
                leaves(),
                None,
            )),
        ),
        (
            "list-view",
            Arc::new(ListViewArray::new(
                item(DataType::Null),
                ScalarBuffer::from(vec![0_i32]),
                ScalarBuffer::from(vec![count as i32]),
                leaves(),
                None,
            )),
        ),
        (
            "empty-struct-items",
            Arc::new(ListArray::new(
                item(empty_structs.data_type().clone()),
                OffsetBuffer::from_lengths([count]),
                empty_structs,
                None,
            )),
        ),
    ]
}

#[test]
fn every_list_kind_is_charged_under_a_lowered_budget() {
    if !in_child(Some(LOWERED_BUDGET_MB)) {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    for (name, column) in list_kinds(3_000_000) {
        let path = write(dir.path(), &format!("{name}.arrow"), column);
        assert_eq!(
            convert_kind(&path, OutputFormat::Jsonl),
            Err("needs-memory".to_string()),
            "{name}"
        );
    }
}

#[test]
fn every_list_kind_of_a_modest_count_still_converts() {
    if !in_child(Some(LOWERED_BUDGET_MB)) {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    for (name, column) in list_kinds(1000) {
        let path = write(dir.path(), &format!("{name}.arrow"), column);
        assert_eq!(convert_kind(&path, OutputFormat::Jsonl), Ok(()), "{name}");
    }
}
