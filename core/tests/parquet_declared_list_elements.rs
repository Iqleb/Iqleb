#![cfg(target_os = "linux")]

use super::declared_size_preflight::nested_list_column;
use crate::common::address_space::cap_address_space;
use crate::common::options::options_for;
use iqleb_core::{convert, OutputFormat};
use std::path::Path;
use std::process::Command;

const CHILD_ENV: &str = "IQLEB_DECLARED_LIST_ELEMENTS_CHILD";
const ADDRESS_SPACE_CAP: u64 = 3 * 1024 * 1024 * 1024;

fn in_child(budget_mb: Option<u64>) -> bool {
    if std::env::var(CHILD_ENV).is_ok() {
        return true;
    }
    let name = std::thread::current().name().unwrap().to_string();
    let mut command = Command::new(std::env::current_exe().unwrap());
    command
        .args(["--exact", &name, "--include-ignored", "--nocapture"])
        .env(CHILD_ENV, "1")
        .env_remove("IQLEB_MEMORY_BUDGET_MB");
    if let Some(budget_mb) = budget_mb {
        command.env("IQLEB_MEMORY_BUDGET_MB", budget_mb.to_string());
    }
    let output = command.output().unwrap();
    assert!(
        output.status.success(),
        "child failed ({:?}):\n{}{}",
        output.status,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    false
}

fn convert_csv(input: &Path) -> Result<(), iqleb_core::IqlebError> {
    convert(
        input,
        &input.with_extension("csv"),
        &options_for(OutputFormat::Csv),
        |_| {},
    )
    .map(|_| ())
}

fn refused_in_child(budget_mb: Option<u64>, values: u64) {
    if !in_child(budget_mb) {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("lists.parquet");
    std::fs::write(&input, nested_list_column(values)).unwrap();
    cap_address_space(ADDRESS_SPACE_CAP);
    let error = convert_csv(&input).expect_err("declared elements must be charged");
    assert_eq!(error.kind(), "needs-memory", "{error}");
}

#[test]
fn nested_list_elements_declared_beyond_any_budget_are_refused_at_the_default_budget() {
    refused_in_child(None, i32::MAX as u64);
}

#[test]
fn nested_list_elements_declared_beyond_a_lowered_budget_are_refused() {
    refused_in_child(Some(256), 4_000_000);
}

#[test]
fn a_nested_list_file_with_few_elements_converts_under_a_lowered_budget() {
    if !in_child(Some(256)) {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("lists.parquet");
    std::fs::write(&input, nested_list_column(10)).unwrap();
    convert_csv(&input).unwrap();
}
