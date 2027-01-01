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

#[path = "orc_stripe_stream_charge/batch_seed.rs"]
mod batch_seed;
#[path = "orc_stripe_stream_charge/reader_seed.rs"]
mod reader_seed;

#[global_allocator]
static ALLOCATOR: TrackingAllocator = TrackingAllocator;

const CHILD_ENV: &str = "IQLEB_ORC_STRIPE_STREAM_CHILD";
const OUTPUT_ENV: &str = "IQLEB_ORC_STRIPE_STREAM_OUTPUT";
const MIB: usize = 1024 * 1024;
const BUDGET_MB: usize = 160;
const PRESENT_TRAILING_MB: usize = 320;
const FOOTER_BUDGET_MB: usize = 160;
const FOOTER_TRAILING_MB: usize = 60;
const ROWS: u64 = 2048;
const SEED: u64 = 11;

fn run_in_child(name: &str, path: &Path, budget_mb: usize) {
    let output = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", name, "--include-ignored", "--nocapture"])
        .env(CHILD_ENV, path)
        .env("IQLEB_MEMORY_BUDGET_MB", budget_mb.to_string())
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

fn run_child(name: &str, shape: reader_seed::Shape, budget_mb: usize, refused: bool) {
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
            assert!(peak < budget_mb * MIB, "peak {peak} {error}");
        } else {
            result.unwrap();
        }
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("stripe.orc");
    reader_seed::write_file(&path, &shape);
    run_in_child(name, &path, budget_mb);
}

fn shape(present_trailing: Option<usize>, footer_trailing: usize) -> reader_seed::Shape {
    reader_seed::Shape {
        stripes: 1,
        rows: ROWS,
        present_trailing,
        footer_trailing,
        seed: SEED,
    }
}

#[test]
fn decoded_present_stream_is_charged_before_it_is_materialised() {
    run_child(
        "decoded_present_stream_is_charged_before_it_is_materialised",
        shape(Some(PRESENT_TRAILING_MB * MIB), 0),
        BUDGET_MB,
        true,
    );
}

#[test]
fn decoded_stripe_footer_is_charged_before_it_is_materialised() {
    run_child(
        "decoded_stripe_footer_is_charged_before_it_is_materialised",
        shape(None, FOOTER_TRAILING_MB * MIB),
        FOOTER_BUDGET_MB,
        true,
    );
}

#[test]
fn streams_within_the_budget_convert() {
    run_child(
        "streams_within_the_budget_convert",
        shape(Some(0), 0),
        BUDGET_MB,
        false,
    );
}

const TEXT_BUDGET_MB: usize = 200;
const TEXT_PEAK_MB: usize = 240;
const NESTED_TEXT_PEAK_MB: usize = 400;
const TEXT_ROWS: u64 = 4096;
const TEXT_WIDTH: usize = 64 * 1024;
const WIDE_ROW_ELEMENTS: u64 = 2048;

fn run_text(
    name: &str,
    text: batch_seed::Text,
    budget_mb: usize,
    peak_mb: usize,
    refused: Option<&str>,
) {
    if let Ok(path) = std::env::var(CHILD_ENV) {
        cap_address_space_above_current(4 << 30);
        let path = Path::new(&path);
        let options = ConvertOptions {
            to: OutputFormat::Csv,
            ..Default::default()
        };
        let result = iqleb_core::convert(path, &path.with_extension("out.csv"), &options, |_| {});
        let peak = PEAK.load(Ordering::Relaxed);
        match refused {
            Some(expected) => {
                let error = result.unwrap_err();
                assert!(error.to_string().contains(expected), "{error}");
            }
            None => result.map(drop).unwrap(),
        }
        assert!(peak < peak_mb * MIB, "peak {peak}");
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("text.orc");
    batch_seed::write_file(&path, &text);
    run_in_child(name, &path, budget_mb);
}

fn check_text(name: &str, layout: batch_seed::Layout, rows: u64, width: usize) {
    let text = batch_seed::Text {
        rows,
        width,
        layout,
        broken_tail: None,
    };
    run_text(name, text, TEXT_BUDGET_MB, TEXT_PEAK_MB, None);
}

#[test]
fn orc_reader_batch_charge_first_shape() {
    check_text(
        "orc_reader_batch_charge_first_shape",
        batch_seed::Layout::Dictionary,
        TEXT_ROWS,
        TEXT_WIDTH,
    );
}

#[test]
fn orc_reader_batch_charge_second_shape() {
    check_text(
        "orc_reader_batch_charge_second_shape",
        batch_seed::Layout::Direct { columns: 8 },
        TEXT_ROWS,
        TEXT_WIDTH / 8,
    );
}

#[test]
fn orc_reader_batch_charge_third_shape() {
    let text = batch_seed::Text {
        rows: TEXT_ROWS / 8,
        width: TEXT_WIDTH,
        layout: batch_seed::Layout::ListedDictionary { elements: 8 },
        broken_tail: None,
    };
    run_text(
        "orc_reader_batch_charge_third_shape",
        text,
        TEXT_BUDGET_MB,
        NESTED_TEXT_PEAK_MB,
        None,
    );
}

#[test]
fn orc_reader_batch_charge_refusal() {
    let text = batch_seed::Text {
        rows: 4,
        width: TEXT_WIDTH,
        layout: batch_seed::Layout::ListedDictionary {
            elements: WIDE_ROW_ELEMENTS,
        },
        broken_tail: None,
    };
    run_text(
        "orc_reader_batch_charge_refusal",
        text,
        TEXT_BUDGET_MB,
        TEXT_PEAK_MB,
        Some("a decoded row"),
    );
}

fn check_broken_tail(name: &str, kind: orc_rust::proto::stream::Kind) {
    let text = batch_seed::Text {
        rows: TEXT_ROWS,
        width: TEXT_WIDTH,
        layout: batch_seed::Layout::Dictionary,
        broken_tail: Some(kind as i32),
    };
    run_text(name, text, TEXT_BUDGET_MB, TEXT_PEAK_MB, None);
}

#[test]
fn orc_reader_batch_charge_first_tail() {
    check_broken_tail(
        "orc_reader_batch_charge_first_tail",
        orc_rust::proto::stream::Kind::Data,
    );
}

#[test]
fn orc_reader_batch_charge_second_tail() {
    check_broken_tail(
        "orc_reader_batch_charge_second_tail",
        orc_rust::proto::stream::Kind::Length,
    );
}

#[test]
fn orc_reader_batch_charge_diagnosis() {
    let text = batch_seed::Text {
        rows: TEXT_ROWS,
        width: TEXT_WIDTH,
        layout: batch_seed::Layout::BesideShortDictionary,
        broken_tail: None,
    };
    run_text(
        "orc_reader_batch_charge_diagnosis",
        text,
        TEXT_BUDGET_MB,
        TEXT_PEAK_MB,
        Some("column 'c1'"),
    );
}

const MANY_ENTRIES: u64 = 90_000_000;
const ENTRY_WIDTH: u64 = 64;
const OVER_ARRAY_BYTES: usize = 65 * MIB;

fn check_entries(name: &str, width: u64, data: usize) {
    let text = batch_seed::Text {
        rows: 1,
        width: data,
        layout: batch_seed::Layout::ListedEntries {
            entries: MANY_ENTRIES,
            width,
        },
        broken_tail: None,
    };
    run_text(name, text, TEXT_BUDGET_MB, TEXT_PEAK_MB, Some("text.orc"));
}

#[test]
fn orc_reader_batch_charge_fourth_shape() {
    check_entries(
        "orc_reader_batch_charge_fourth_shape",
        ENTRY_WIDTH,
        OVER_ARRAY_BYTES,
    );
}

#[test]
fn orc_reader_batch_charge_fifth_shape() {
    check_entries("orc_reader_batch_charge_fifth_shape", 0, 0);
}

#[test]
fn orc_reader_batch_charge_sixth_shape() {
    let text = batch_seed::Text {
        rows: 1,
        width: 40 * MIB,
        layout: batch_seed::Layout::Direct { columns: 6 },
        broken_tail: None,
    };
    run_text(
        "orc_reader_batch_charge_sixth_shape",
        text,
        TEXT_BUDGET_MB,
        TEXT_PEAK_MB,
        Some("a decoded row"),
    );
}

const LARGE_PEAK_MB: usize = 400;
const LARGE_ROWS: u64 = 16;
const LARGE_WIDTH: usize = 24 * MIB;

#[test]
fn orc_reader_batch_charge_seventh_shape() {
    check_text(
        "orc_reader_batch_charge_seventh_shape",
        batch_seed::Layout::Alternate { form: 0 },
        TEXT_ROWS,
        TEXT_WIDTH,
    );
}

#[test]
fn orc_reader_batch_charge_eighth_shape() {
    check_text(
        "orc_reader_batch_charge_eighth_shape",
        batch_seed::Layout::Alternate { form: 1 },
        TEXT_ROWS,
        TEXT_WIDTH,
    );
}

#[test]
fn orc_reader_batch_charge_ninth_shape() {
    let text = batch_seed::Text {
        rows: LARGE_ROWS,
        width: LARGE_WIDTH,
        layout: batch_seed::Layout::Alternate { form: 2 },
        broken_tail: None,
    };
    run_text(
        "orc_reader_batch_charge_ninth_shape",
        text,
        TEXT_BUDGET_MB,
        LARGE_PEAK_MB,
        None,
    );
}

const IDENTITY_SMALL_BUDGET_MB: usize = 160;
const IDENTITY_LARGE_BUDGET_MB: usize = 4096;

#[test]
fn smaller_orc_batches_convert_to_the_same_bytes() {
    if let Ok(path) = std::env::var(CHILD_ENV) {
        let path = Path::new(&path);
        let options = ConvertOptions {
            to: OutputFormat::Csv,
            ..Default::default()
        };
        let out = std::env::var(OUTPUT_ENV).unwrap();
        iqleb_core::convert(path, Path::new(&out), &options, |_| {}).unwrap();
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    for (at, (layout, rows)) in [
        (batch_seed::Layout::Dictionary, TEXT_ROWS / 2),
        (batch_seed::Layout::Direct { columns: 3 }, TEXT_ROWS / 4),
        (
            batch_seed::Layout::ListedDictionary { elements: 3 },
            TEXT_ROWS / 4,
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let path = dir.path().join(format!("same{at}.orc"));
        let text = batch_seed::Text {
            rows,
            width: TEXT_WIDTH,
            layout,
            broken_tail: None,
        };
        batch_seed::write_file(&path, &text);
        let outputs = [IDENTITY_SMALL_BUDGET_MB, IDENTITY_LARGE_BUDGET_MB].map(|budget| {
            let out = dir.path().join(format!("same{at}-{budget}.csv"));
            let status = Command::new(std::env::current_exe().unwrap())
                .args(["--exact", "smaller_orc_batches_convert_to_the_same_bytes"])
                .env(CHILD_ENV, &path)
                .env(OUTPUT_ENV, &out)
                .env("IQLEB_MEMORY_BUDGET_MB", budget.to_string())
                .status()
                .unwrap();
            assert!(status.success(), "layout {at} budget {budget}");
            std::fs::read(out).unwrap()
        });
        assert!(!outputs[0].is_empty());
        assert!(outputs[0] == outputs[1], "layout {at}");
    }
}
