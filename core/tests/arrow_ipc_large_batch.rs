use crate::arrow_ipc::support::parquet_rows;
use crate::common::ipc_file::ipc_bytes;
use crate::common::{convert_to, write_file};

use arrow::array::{ArrayRef, RecordBatch, StringArray};
use arrow::ipc::writer::IpcWriteOptions;
use arrow::ipc::CompressionType;
use iqleb_core::{
    convert, map_conversions, ConvertOptions, ConvertReport, IqlebError, OutputFormat,
};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;

const CHILD_ENV: &str = "IQLEB_LARGE_BATCH_CHILD";
const MIB: usize = 1024 * 1024;
const LZ4_MAGIC: [u8; 4] = [0x04, 0x22, 0x4d, 0x18];

fn in_child_with_budget(budget_mb: u32) -> bool {
    if std::env::var(CHILD_ENV).is_ok() {
        return true;
    }
    let name = std::thread::current().name().unwrap().to_string();
    let output = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", &name, "--include-ignored", "--nocapture"])
        .env(CHILD_ENV, "1")
        .env("IQLEB_MEMORY_BUDGET_MB", budget_mb.to_string())
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "child with a {budget_mb} MiB budget failed ({:?}):\n{}{}",
        output.status,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    false
}

fn cell(row: usize) -> String {
    format!("{row:08}{}", "ab".repeat((MIB - 8) / 2))
}

fn compressed_file(dir: &Path, name: &str, codec: CompressionType, rows: usize) -> PathBuf {
    wide_file(dir, name, codec, rows, 1)
}

fn wide_file(
    dir: &Path,
    name: &str,
    codec: CompressionType,
    rows: usize,
    columns: usize,
) -> PathBuf {
    let batch = RecordBatch::try_from_iter((0..columns).map(|column| {
        let values = StringArray::from_iter_values((0..rows).map(cell));
        (format!("c{column}"), Arc::new(values) as ArrayRef)
    }))
    .unwrap();
    let options = IpcWriteOptions::default()
        .try_with_compression(Some(codec))
        .unwrap();
    write_file(dir, name, ipc_bytes(&batch, options))
}

fn small_lz4_file(columns: usize) -> Vec<u8> {
    let batch = RecordBatch::try_from_iter((0..columns).map(|column| {
        (
            format!("c{column}"),
            Arc::new(StringArray::from_iter_values(
                (0..100).map(|_| "x".repeat(300)),
            )) as ArrayRef,
        )
    }))
    .unwrap();
    let options = IpcWriteOptions::default()
        .try_with_compression(Some(CompressionType::LZ4_FRAME))
        .unwrap();
    ipc_bytes(&batch, options)
}

fn declare_lengths(mut data: Vec<u8>, lengths: &[i64]) -> Vec<u8> {
    let starts: Vec<usize> = data
        .windows(LZ4_MAGIC.len())
        .enumerate()
        .filter(|(_, window)| *window == LZ4_MAGIC)
        .map(|(at, _)| at)
        .collect();
    assert!(starts.len() >= lengths.len());
    for (at, length) in starts.iter().zip(lengths) {
        data[at - 8..*at].copy_from_slice(&length.to_le_bytes());
    }
    data
}

fn to_csv(input: &Path, output: &Path) -> Result<ConvertReport, IqlebError> {
    let options = ConvertOptions {
        to: OutputFormat::Csv,
        ..Default::default()
    };
    convert(input, output, &options, |_| {})
}

fn refusal(input: &Path) -> String {
    let inspected = iqleb_core::inspect(input, None).expect_err("inspect must refuse");
    let converted = to_csv(input, &input.with_extension("csv")).expect_err("convert must refuse");
    assert_eq!(inspected.kind(), "needs-memory", "{inspected}");
    assert_eq!(converted.kind(), "needs-memory", "{converted}");
    assert_eq!(inspected.to_string(), converted.to_string());
    converted.to_string()
}

#[test]
fn a_compressed_batch_over_64_mib_converts_when_the_budget_holds_it() {
    if !in_child_with_budget(1024) {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    for (name, codec) in [
        ("lz4.arrow", CompressionType::LZ4_FRAME),
        ("zstd.arrow", CompressionType::ZSTD),
    ] {
        let input = compressed_file(dir.path(), name, codec, 80);
        let csv = std::fs::read(convert_to(&input, OutputFormat::Csv)).unwrap();
        assert_eq!(csv.len(), 3 + 80 * (MIB + 1), "{name}");
        assert!(csv[3..3 + 10].starts_with(b"00000000ab"), "{name}");
        assert_eq!(
            parquet_rows(&convert_to(&input, OutputFormat::Parquet)),
            80,
            "{name}"
        );
    }
}

#[test]
fn a_compressed_batch_above_what_the_budget_holds_is_refused_with_its_size_and_advice() {
    if !in_child_with_budget(256) {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let input = compressed_file(dir.path(), "big.arrow", CompressionType::LZ4_FRAME, 200);
    let message = refusal(&input);
    assert!(message.contains("200 MiB"), "{message}");
    assert!(message.contains("170 MiB"), "{message}");
    assert!(
        message.contains("IQLEB_MEMORY_BUDGET_MB to 300"),
        "{message}"
    );
    assert!(message.contains("chunksize=16384"), "{message}");
}

#[test]
fn a_declared_length_above_the_budget_is_refused_before_any_allocation() {
    if !in_child_with_budget(512) {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let declared = |name: &str, columns, lengths: &[i64]| {
        let data = declare_lengths(small_lz4_file(columns), lengths);
        assert!(data.len() < 4096);
        write_file(dir.path(), name, data)
    };
    let message = refusal(&declared("one.arrow", 1, &[400 << 20]));
    assert!(message.contains("400 MiB"), "{message}");
    assert!(message.contains("341 MiB"), "{message}");
    assert!(
        message.contains("IQLEB_MEMORY_BUDGET_MB to 600"),
        "{message}"
    );
    assert!(message.contains("chunksize=16384"), "{message}");

    let message = refusal(&declared("sum.arrow", 2, &[200 << 20, 200 << 20]));
    assert!(message.contains("400 MiB"), "{message}");

    let message = refusal(&declared("huge.arrow", 1, &[1 << 45]));
    assert!(!message.contains("IQLEB_MEMORY_BUDGET_MB"), "{message}");
    assert!(message.contains("chunksize=16384"), "{message}");

    let message = refusal(&declared("two_gib.arrow", 1, &[2 << 30]));
    assert!(!message.contains("IQLEB_MEMORY_BUDGET_MB"), "{message}");

    let message = refusal(&declared(
        "overflow.arrow",
        4,
        &[i64::MAX, i64::MAX, i64::MAX],
    ));
    assert!(!message.contains("IQLEB_MEMORY_BUDGET_MB"), "{message}");

    let within = declared("within.arrow", 2, &[30 << 20, 30 << 20]);
    let error = iqleb_core::inspect(&within, None).expect_err("the buffers are not that long");
    assert_eq!(error.kind(), "invalid-data", "{error}");
}

#[test]
fn parallel_conversions_share_the_budget_when_deciding_what_a_batch_may_hold() {
    if !in_child_with_budget(1280) {
        return;
    }
    if std::thread::available_parallelism().map_or(1, |n| n.get()) < 2 {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let input = declared_batch(dir.path(), "big.arrow", 450 << 20);
    assert_eq!(error_kinds(&input), ["invalid-data", "invalid-data"]);
    let results = map_conversions(&[0, 1], 2, |index| {
        to_csv(&input, &dir.path().join(format!("out{index}.csv")))
    });
    for result in results {
        assert_eq!(result.expect_err("a shared budget").kind(), "needs-memory");
    }
}

const ATTEMPT_ENV: &str = "IQLEB_LARGE_BATCH_ATTEMPT";
const JOBS_ENV: &str = "IQLEB_LARGE_BATCH_JOBS";
const ATTEMPT_TEST: &str = "arrow_ipc_large_batch::attempt";

#[test]
fn attempt() {
    let Ok(input) = std::env::var(ATTEMPT_ENV) else {
        return;
    };
    let jobs: usize = std::env::var(JOBS_ENV)
        .ok()
        .and_then(|jobs| jobs.parse().ok())
        .unwrap_or(1);
    let input = PathBuf::from(input);
    let run = |index: &usize| to_csv(&input, &input.with_file_name(format!("out{index}.csv")));
    let result = if jobs == 1 {
        run(&0)
    } else {
        map_conversions(&[0, 1], jobs, run).remove(0)
    };
    match result {
        Ok(_) => println!("RESULT:ok"),
        Err(error) => println!("RESULT:{error}"),
    }
}

fn attempt_with(input: &Path, budget_mb: u64, jobs: usize) -> String {
    let output = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", ATTEMPT_TEST, "--nocapture"])
        .env(ATTEMPT_ENV, input)
        .env(JOBS_ENV, jobs.to_string())
        .env("IQLEB_MEMORY_BUDGET_MB", budget_mb.to_string())
        .output()
        .unwrap();
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .find_map(|line| line.strip_prefix("RESULT:"))
        .unwrap_or_else(|| panic!("no result from the attempt: {output:?}"))
        .to_string()
}

fn advised(message: &str) -> u64 {
    message
        .split("IQLEB_MEMORY_BUDGET_MB to ")
        .nth(1)
        .and_then(|rest| rest.split(' ').next())
        .and_then(|value| value.parse().ok())
        .unwrap_or_else(|| panic!("no budget advice in: {message}"))
}

fn assert_advice_works(input: &Path, jobs: usize, start_mb: u64) -> u64 {
    let refused = attempt_with(input, start_mb, jobs);
    let advice = advised(&refused);
    assert_eq!(attempt_with(input, advice, jobs), "ok", "{refused}");
    assert_ne!(attempt_with(input, advice - 1, jobs), "ok", "{refused}");
    advice
}

#[test]
fn the_advised_budget_converts_the_file_on_the_first_try() {
    let dir = tempfile::tempdir().unwrap();
    for (name, codec) in [
        ("lz4", CompressionType::LZ4_FRAME),
        ("zstd", CompressionType::ZSTD),
    ] {
        let one = compressed_file(dir.path(), &format!("{name}_one.arrow"), codec, 150);
        assert_advice_works(&one, 1, 128);
        let many = wide_file(dir.path(), &format!("{name}_many.arrow"), codec, 4, 40);
        assert_advice_works(&many, 1, 128);
    }
}

#[test]
fn the_limit_never_falls_below_64_mib() {
    if !in_child_with_budget(80) {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let within = declared_batch(dir.path(), "within.arrow", 50 << 20);
    let error = iqleb_core::inspect(&within, None).expect_err("the buffers are not that long");
    assert_eq!(error.kind(), "invalid-data", "{error}");
    let above = declared_batch(dir.path(), "above.arrow", 70 << 20);
    let error = iqleb_core::inspect(&above, None).expect_err("above the limit");
    let message = error.to_string();
    assert_eq!(error.kind(), "needs-memory", "{message}");
    assert!(message.contains("70 MiB"), "{message}");
    assert!(message.contains("64 MiB that can be decoded"), "{message}");
}

#[test]
fn the_advice_under_parallel_conversions_is_scaled_by_the_jobs() {
    if std::thread::available_parallelism().map_or(1, |n| n.get()) < 2 {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let input = declared_batch(dir.path(), "big.arrow", 450 << 20);
    let alone = advised(&attempt_with(&input, 256, 1));
    let refused = attempt_with(&input, 1280, 2);
    let shared = advised(&refused);
    assert!(is_admitted(&attempt_with(&input, shared, 2)), "{refused}");
    assert!(
        !is_admitted(&attempt_with(&input, shared - 1, 2)),
        "{refused}"
    );
    assert!(
        shared + 1 >= 2 * alone && shared <= 2 * alone,
        "{alone} {shared}"
    );
}

#[test]
fn a_batch_near_its_real_peak_is_admitted_for_convert_and_inspect() {
    if !in_child_with_budget(1024) {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    for (name, mib) in [("rows_6m.arrow", 458), ("rows_8m.arrow", 611)] {
        let input = declared_batch(dir.path(), name, mib << 20);
        assert_eq!(
            error_kinds(&input),
            ["invalid-data", "invalid-data"],
            "{name}"
        );
    }
}

#[test]
fn a_batch_above_the_limit_is_refused_for_convert_and_inspect() {
    if !in_child_with_budget(1024) {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let input = declared_batch(dir.path(), "over.arrow", 700 << 20);
    assert_eq!(error_kinds(&input), ["needs-memory", "needs-memory"]);
    let message = refusal(&input);
    assert!(message.contains("700 MiB"), "{message}");
    assert!(message.contains("682 MiB"), "{message}");
}

#[test]
fn the_limit_is_two_thirds_of_the_memory_share() {
    if !in_child_with_budget(1024) {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let limit = 715_827_882;
    let at = declared_batch(dir.path(), "at.arrow", limit);
    assert_eq!(error_kinds(&at), ["invalid-data", "invalid-data"]);
    let above = declared_batch(dir.path(), "above.arrow", limit + 1);
    assert_eq!(error_kinds(&above), ["needs-memory", "needs-memory"]);
}

#[test]
fn the_advised_budget_is_the_smallest_that_admits_the_batch() {
    let dir = tempfile::tempdir().unwrap();
    let input = declared_batch(dir.path(), "advice.arrow", 611 << 20);
    let refused = attempt_with(&input, 512, 1);
    assert!(!is_admitted(&refused), "{refused}");
    assert_eq!(advised(&refused), 917, "{refused}");
    assert!(is_admitted(&attempt_with(&input, 917, 1)));
    assert!(!is_admitted(&attempt_with(&input, 916, 1)));
}

fn declared_batch(dir: &Path, name: &str, bytes: i64) -> PathBuf {
    write_file(dir, name, declare_lengths(small_lz4_file(1), &[bytes]))
}

fn error_kinds(input: &Path) -> [String; 2] {
    let inspected = iqleb_core::inspect(input, None).expect_err("the buffers are not that long");
    let converted =
        to_csv(input, &input.with_extension("csv")).expect_err("the buffers are not that long");
    [inspected.kind().to_string(), converted.kind().to_string()]
}

fn is_admitted(message: &str) -> bool {
    !message.contains("can be decoded at once")
}
