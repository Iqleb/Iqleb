use std::path::Path;
use std::sync::Mutex;

use iqleb_core::{convert, inspect, ConvertOptions, OutputFormat};

const LIMIT: usize = 16 * 1024 * 1024;
const BOM: &[u8] = b"\xEF\xBB\xBF";
const SECOND_LINE: &[u8] = b"{\"a\":\"y\"}\n";
const TERMINATORS: [&[u8]; 3] = [b"\n", b"\r\n", b""];

static ENV: Mutex<()> = Mutex::new(());

fn record(len: usize) -> Vec<u8> {
    let mut bytes = b"{\"a\":\"".to_vec();
    bytes.resize(len - 2, b'x');
    bytes.extend_from_slice(b"\"}");
    bytes
}

fn file_bytes(len: usize, terminator: &[u8], bom: bool, second_line: bool) -> Vec<u8> {
    let mut bytes = if bom { BOM.to_vec() } else { Vec::new() };
    bytes.extend_from_slice(&record(len));
    bytes.extend_from_slice(terminator);
    if second_line {
        if terminator.is_empty() {
            bytes.push(b'\n');
        }
        bytes.extend_from_slice(SECOND_LINE);
    }
    bytes
}

fn convert_rows(path: &Path) -> Result<u64, String> {
    let options = ConvertOptions {
        to: OutputFormat::Csv,
        ..Default::default()
    };
    convert(path, &path.with_extension("csv"), &options, |_| {})
        .map(|summary| summary.rows)
        .map_err(|error| error.to_string())
}

fn assert_boundary(parallel: bool) {
    let _env = ENV.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if parallel {
        std::env::set_var("IQLEB_TEXT_PARALLEL_MIN_BYTES", "1");
        std::env::set_var("IQLEB_TEXT_PARALLEL_CHUNK_BYTES", "1000000");
    } else {
        std::env::set_var("IQLEB_TEXT_PARALLEL_MIN_BYTES", "999999999999");
    }
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("record.jsonl");
    for len in [LIMIT - 1, LIMIT, LIMIT + 1] {
        for terminator in TERMINATORS {
            for (bom, second_line) in [(false, false), (true, false), (false, true), (true, true)] {
                std::fs::write(&path, file_bytes(len, terminator, bom, second_line)).unwrap();
                let outcome = convert_rows(&path);
                let label = format!(
                    "len={len} terminator={terminator:?} bom={bom} second_line={second_line}"
                );
                if len > LIMIT {
                    let message = outcome.expect_err(&label);
                    assert!(
                        message.contains("16.0 MiB safety limit"),
                        "{label}: {message}"
                    );
                } else {
                    assert_eq!(outcome, Ok(1 + u64::from(second_line)), "{label}");
                }
            }
        }
    }
}

#[test]
fn the_sequential_reader_does_not_count_the_line_break_against_the_record_limit() {
    assert_boundary(false);
}

#[test]
fn the_parallel_reader_does_not_count_the_line_break_against_the_record_limit() {
    assert_boundary(true);
}

#[test]
fn inspect_does_not_count_the_line_break_against_the_record_limit() {
    let _env = ENV.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("record.jsonl");
    for (len, terminator, accepted) in [
        (LIMIT, &b"\r\n"[..], true),
        (LIMIT, &b"\n"[..], true),
        (LIMIT + 1, &b"\r\n"[..], false),
        (LIMIT + 1, &b"\n"[..], false),
    ] {
        std::fs::write(&path, file_bytes(len, terminator, false, false)).unwrap();
        assert_eq!(
            inspect(&path, None).is_ok(),
            accepted,
            "len={len} terminator={terminator:?}"
        );
    }
}
