use std::fs;
use std::io::Write as _;
use std::path::PathBuf;
use std::process::Command;

use iqleb_core::{Codec, ConvertOptions};

const CHILD: &str = "IQLEB_PARQUET_CHILD";
const INPUT_KEY: &str = "IQLEB_PARQUET_INPUT";
const OUTPUT_KEY: &str = "IQLEB_PARQUET_OUTPUT";
const MIN_CPU_SLOTS_FOR_ENCODE_WORKERS: usize = 3;

fn has_encode_worker_slots(test_name: &str) -> bool {
    let available = std::thread::available_parallelism().map_or(1, |n| n.get());
    let slots = std::env::var("IQLEB_CPU_BUDGET")
        .ok()
        .and_then(|v| v.parse::<usize>().ok())
        .filter(|&n| n > 0)
        .map_or(available, |n| n.min(available));
    let enough = slots >= MIN_CPU_SLOTS_FOR_ENCODE_WORKERS;
    if !enough {
        eprintln!(
            "skipping {test_name}: Parquet encode workers need {MIN_CPU_SLOTS_FOR_ENCODE_WORKERS} CPU slots, found {slots}"
        );
    }
    enough
}

fn fixture_csv(path: &std::path::Path) {
    let mut f = fs::File::create(path).unwrap();
    writeln!(f, "id,name,score").unwrap();
    for i in 0..5000u32 {
        writeln!(f, "{i},name-{},{}", i % 7, i as f64 / 3.0).unwrap();
    }
}

fn child_converts(jobs: &str, input: &std::path::Path, output: &std::path::Path) {
    let exe = std::env::current_exe().expect("test binary path");
    let child = Command::new(exe)
        .arg("--exact")
        .arg("parquet_parallel::parquet_parallel")
        .arg("--nocapture")
        .env(CHILD, "1")
        .env("IQLEB_PARQUET_JOBS", jobs)
        .env(INPUT_KEY, input)
        .env(OUTPUT_KEY, output)
        .output()
        .expect("spawn conversion child");
    assert!(
        crate::common::passed_one_test(&child),
        "conversion child failed for jobs={jobs}: {child:?}"
    );
}

#[test]
fn parquet_parallel() {
    if std::env::var(CHILD).as_deref() == Ok("1") {
        let input = PathBuf::from(std::env::var(INPUT_KEY).expect("child needs input"));
        let output = PathBuf::from(std::env::var(OUTPUT_KEY).expect("child needs output"));
        let options = ConvertOptions {
            codec: Codec::Zstd { level: 22 },
            row_group_size: 1024,
            ..Default::default()
        };
        iqleb_core::convert(&input, &output, &options, |_| {}).expect("child conversion succeeds");
        return;
    }

    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("input.csv");
    fixture_csv(&input);

    let mut reference: Option<Vec<u8>> = None;
    for jobs in ["1", "4"] {
        let output = dir.path().join(format!("jobs-{jobs}.parquet"));
        child_converts(jobs, &input, &output);
        let bytes = fs::read(&output).unwrap();
        if let Some(ref ref_bytes) = reference {
            assert_eq!(
                ref_bytes, &bytes,
                "output differs between jobs=1 and jobs={jobs}"
            );
        } else {
            reference = Some(bytes);
        }
    }

    let again = dir.path().join("again.parquet");
    child_converts("4", &input, &again);
    assert_eq!(reference, Some(fs::read(&again).unwrap()));
}

fn child_converts_expect_failure(
    test_name: &str,
    env_vars: &[(&str, &str)],
    input: &std::path::Path,
    output: &std::path::Path,
) {
    let exe = std::env::current_exe().expect("test binary path");
    let mut cmd = Command::new(exe);
    cmd.arg("--exact")
        .arg(test_name)
        .arg("--nocapture")
        .env(CHILD, "1")
        .env(INPUT_KEY, input)
        .env(OUTPUT_KEY, output);
    for &(k, v) in env_vars {
        cmd.env(k, v);
    }
    let child = cmd.output().expect("spawn conversion child");
    assert!(
        crate::common::passed_one_test(&child),
        "conversion child failed for {test_name}: {child:?}"
    );
}

fn injected_failure_is_typed_and_leaves_no_temporary_file(test_name: &str, hook: &str) {
    if std::env::var(CHILD).as_deref() == Ok("1") {
        let input = PathBuf::from(std::env::var(INPUT_KEY).expect("child needs input"));
        let output = PathBuf::from(std::env::var(OUTPUT_KEY).expect("child needs output"));
        let options = ConvertOptions {
            codec: Codec::Snappy,
            row_group_size: 1024,
            parquet_jobs: Some(2),
            ..Default::default()
        };
        let err = iqleb_core::convert(&input, &output, &options, |_| {})
            .expect_err("the injected failure must return a typed failure");
        assert_eq!(err.kind(), "write-failed");
        assert!(
            err.to_string()
                .contains("encode workers terminated unexpectedly"),
            "unexpected error message: {err}"
        );
        assert_eq!(fs::read(&output).unwrap(), b"preserved destination content");
        return;
    }

    if !has_encode_worker_slots(test_name) {
        return;
    }

    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("input.csv");
    fixture_csv(&input);
    let output = dir.path().join("out.parquet");
    fs::write(&output, b"preserved destination content").unwrap();

    child_converts_expect_failure(
        test_name,
        &[(hook, "1"), ("IQLEB_PARQUET_JOBS", "2")],
        &input,
        &output,
    );

    assert_eq!(fs::read(&output).unwrap(), b"preserved destination content");
    for entry in fs::read_dir(dir.path()).unwrap() {
        let name = entry.unwrap().file_name().to_string_lossy().into_owned();
        assert!(!name.contains("iqleb-tmp"), "leaked temporary file: {name}");
    }
}

#[test]
fn parquet_worker_panic_is_typed_failure_and_leaves_no_temporary_file() {
    injected_failure_is_typed_and_leaves_no_temporary_file(
        "parquet_parallel::parquet_worker_panic_is_typed_failure_and_leaves_no_temporary_file",
        "IQLEB_PARQUET_TEST_WORKER_PANIC",
    );
}

#[test]
fn parquet_duplicate_row_group_is_typed_failure() {
    injected_failure_is_typed_and_leaves_no_temporary_file(
        "parquet_parallel::parquet_duplicate_row_group_is_typed_failure",
        "IQLEB_PARQUET_TEST_DUPLICATE_ROW_GROUP",
    );
}
