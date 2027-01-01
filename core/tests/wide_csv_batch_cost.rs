#![cfg(target_os = "linux")]

use crate::common::{convert_to, passed_one_test};
use iqleb_core::OutputFormat;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const CHILD: &str = "IQLEB_WIDE_COST_CHILD";
const CELLS: usize = 6_144_000;
const WIDE_COLUMNS: usize = 6 * 16_384;
const COLUMN_CHARGE_BYTES: usize = 5 * 1024;
const CHARGE_TOLERANCE_BYTES: usize = COLUMN_CHARGE_BYTES / 8;

fn csv(dir: &Path, name: &str, columns: usize) -> PathBuf {
    let header = (0..columns)
        .map(|i| format!("c{i}"))
        .collect::<Vec<_>>()
        .join(",");
    let row = (0..columns)
        .map(|i| (i % 97).to_string())
        .collect::<Vec<_>>()
        .join(",");
    let mut text = header + "\n";
    for _ in 0..CELLS / columns {
        text.push_str(&row);
        text.push('\n');
    }
    let path = dir.join(name);
    std::fs::write(&path, text).unwrap();
    path
}

fn peak_bytes() -> usize {
    let status = std::fs::read_to_string("/proc/self/status").unwrap();
    let kib: usize = status
        .lines()
        .find_map(|line| line.strip_prefix("VmHWM:"))
        .and_then(|rest| rest.trim().trim_end_matches("kB").trim().parse().ok())
        .unwrap();
    kib * 1024
}

#[test]
fn the_memory_per_column_stays_within_the_documented_charge() {
    let output = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "wide_csv_batch_cost::memory_per_column_child",
            "--nocapture",
        ])
        .env(CHILD, "1")
        .stdin(Stdio::null())
        .output()
        .expect("spawn the measuring child");
    assert!(
        passed_one_test(&output),
        "{:?}\n{}",
        output.status,
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn memory_per_column_child() {
    if std::env::var_os(CHILD).is_none() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let wide = csv(dir.path(), "wide.csv", WIDE_COLUMNS);
    let before = peak_bytes();
    convert_to(&wide, OutputFormat::Arrow);
    let per_column = (peak_bytes() - before) / WIDE_COLUMNS;
    assert!(
        per_column <= COLUMN_CHARGE_BYTES + CHARGE_TOLERANCE_BYTES,
        "{per_column} bytes per column against a charge of {COLUMN_CHARGE_BYTES}"
    );
}
