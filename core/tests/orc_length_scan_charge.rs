#![cfg(target_os = "linux")]

#[path = "common/address_space.rs"]
mod address_space;

#[path = "common/peak_alloc.rs"]
mod peak_alloc;

use address_space::cap_address_space_above_current;
use iqleb_core::{ConvertOptions, OutputFormat};
use peak_alloc::{TrackingAllocator, PEAK};
use std::path::Path;
use std::process::Command;
use std::sync::atomic::Ordering;

#[path = "orc_length_scan/reader_seed.rs"]
mod reader_seed;

#[global_allocator]
static ALLOCATOR: TrackingAllocator = TrackingAllocator;

const CHILD_ENV: &str = "IQLEB_ORC_LENGTH_SCAN_CHILD";
const MIB: usize = 1024 * 1024;
const BUDGET_MB: usize = 160;
const TRAILING_MB: usize = 320;
const ROWS: u64 = 2048;
const SEED: u64 = 11;

fn run_child(name: &str, trailing: usize, refused: bool) {
    if let Ok(path) = std::env::var(CHILD_ENV) {
        cap_address_space_above_current(1 << 30);
        let path = Path::new(&path);
        let options = ConvertOptions {
            to: OutputFormat::Csv,
            ..Default::default()
        };
        let result = iqleb_core::convert(path, &path.with_extension("out.csv"), &options, |_| {});
        let peak = PEAK.load(Ordering::Relaxed);
        if refused {
            let error = result.unwrap_err();
            assert_eq!(error.kind(), "needs-memory", "{error}");
            assert!(
                error.to_string().contains("IQLEB_MEMORY_BUDGET_MB"),
                "{error}"
            );
            assert!(peak < trailing / 2, "peak {peak} {error}");
        } else {
            result.unwrap();
        }
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("lists.orc");
    reader_seed::write_list_file(&path, 1, ROWS, trailing, SEED);
    let output = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", name, "--include-ignored", "--nocapture"])
        .env(CHILD_ENV, &path)
        .env("IQLEB_MEMORY_BUDGET_MB", BUDGET_MB.to_string())
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{:?}\n{}{}",
        output.status,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn decoded_length_stream_is_charged_before_it_is_materialised() {
    run_child(
        "decoded_length_stream_is_charged_before_it_is_materialised",
        TRAILING_MB * MIB,
        true,
    );
}

#[test]
fn a_length_stream_within_the_budget_converts() {
    run_child("a_length_stream_within_the_budget_converts", 0, false);
}
