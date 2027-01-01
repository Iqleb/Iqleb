#![cfg(target_os = "linux")]

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use iqleb_core::{convert, ConvertOptions, OutputFormat};

const CHILD_PATH: &str = "IQLEB_RECORD_BOUND_CHILD_PATH";
const ADDRESS_SPACE_KIB: u64 = 768 * 1024;
const BUDGET_MB: &str = "256";
const REFUSED_ITEMS: usize = 300_000;
const WRITABLE_ITEMS: usize = 150_000;

fn nested_record(items: usize) -> String {
    format!("{{\"a\":[{}]}}", vec!["[1]"; items].join(","))
}

fn run_child(path: &Path) -> String {
    let output = Command::new("sh")
        .arg("-c")
        .arg(format!(
            "ulimit -v {ADDRESS_SPACE_KIB}; exec \"$0\" --exact json_parquet_record_bound::outcome_child --nocapture"
        ))
        .arg(std::env::current_exe().unwrap())
        .env(CHILD_PATH, path)
        .env("IQLEB_MEMORY_BUDGET_MB", BUDGET_MB)
        .stdin(Stdio::null())
        .output()
        .unwrap();
    let log = String::from_utf8_lossy(&output.stdout);
    assert!(
        crate::common::passed_one_test(&output),
        "{log}{}",
        String::from_utf8_lossy(&output.stderr)
    );
    log.lines()
        .find_map(|line| line.strip_prefix("OUTCOME ").map(str::to_owned))
        .unwrap_or_else(|| panic!("no outcome in {log}"))
}

#[test]
fn outcome_child() {
    let Ok(path) = std::env::var(CHILD_PATH) else {
        return;
    };
    let path = PathBuf::from(path);
    let options = ConvertOptions {
        to: OutputFormat::Parquet,
        ..Default::default()
    };
    let outcome = match convert(&path, &path.with_extension("parquet"), &options, |_| {}) {
        Ok(_) => "converted".to_owned(),
        Err(error) => format!("{} {error}", error.kind()),
    };
    println!("OUTCOME {outcome}");
}

fn file(items: usize) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("record.json");
    std::fs::write(&path, format!("[{}]", nested_record(items))).unwrap();
    (dir, path)
}

#[test]
fn a_record_the_parquet_writer_cannot_write_is_refused_by_the_reader() {
    let (_dir, path) = file(REFUSED_ITEMS);
    let outcome = run_child(&path);
    assert!(
        outcome.starts_with("needs-memory") && outcome.contains("JSON nested-list state requires"),
        "{outcome}"
    );
}

#[test]
fn a_record_the_parquet_writer_can_write_still_converts() {
    let (_dir, path) = file(WRITABLE_ITEMS);
    assert_eq!(run_child(&path), "converted");
}
