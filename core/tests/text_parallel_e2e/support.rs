#![allow(dead_code)]

use std::env;
use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use iqleb_core::{convert, ConvertOptions, CsvOptions, OutputFormat};

pub(crate) const CHILD: &str = "IQLEB_TEXT_PARALLEL_E2E_CHILD";
pub(crate) const INPUT_KEY: &str = "IQLEB_TEXT_PARALLEL_E2E_INPUT";
pub(crate) const OUTPUT_KEY: &str = "IQLEB_TEXT_PARALLEL_E2E_OUTPUT";
pub(crate) const EXPECT_ROWS_KEY: &str = "IQLEB_TEXT_PARALLEL_E2E_EXPECT_ROWS";
pub(crate) const EXIT_RANGE_KEY: &str = "IQLEB_TEXT_PARALLEL_TEST_EXIT_RANGE";
pub(crate) const DIALECT_KEY: &str = "IQLEB_TEXT_PARALLEL_E2E_DIALECT";
pub(crate) const MARKER_KEY: &str = "IQLEB_TEXT_PARALLEL_TEST_MARKER";
pub(crate) const EXPECT_MARKER_KEY: &str = "IQLEB_TEXT_PARALLEL_E2E_EXPECT_MARKER";
pub(crate) const EXPECT_DETAIL_KEY: &str = "IQLEB_TEXT_PARALLEL_E2E_EXPECT_DETAIL";
pub(crate) const EXPECT_NOTE_KEY: &str = "IQLEB_TEXT_PARALLEL_E2E_EXPECT_NOTE";

pub(crate) const FORCE_PARALLEL: &[(&str, &str)] = &[
    ("IQLEB_TEXT_PARALLEL_MIN_BYTES", "512"),
    ("IQLEB_TEXT_PARALLEL_CHUNK_BYTES", "64"),
    ("IQLEB_TEXT_PARALLEL_JOBS", "4"),
];

pub(crate) const FORCE_PARALLEL_JSONL_PARQUET: &[(&str, &str)] = &[
    ("IQLEB_TEXT_PARALLEL_MIN_BYTES", "512"),
    ("IQLEB_TEXT_PARALLEL_CHUNK_BYTES", "64"),
    ("IQLEB_TEXT_PARALLEL_JOBS", "4"),
    ("IQLEB_CPU_BUDGET", "8"),
];

pub(crate) const FORCE_SEQUENTIAL: &[(&str, &str)] =
    &[("IQLEB_TEXT_PARALLEL_MIN_BYTES", "999999999999")];

pub(crate) fn is_child() -> bool {
    env::var(CHILD).as_deref() == Ok("1")
}

pub(crate) fn child_paths() -> (PathBuf, PathBuf) {
    let path = |key: &str, missing: &str| PathBuf::from(env::var(key).expect(missing));
    (
        path(INPUT_KEY, "child needs input"),
        path(OUTPUT_KEY, "child needs output"),
    )
}

pub(crate) fn has_four_logical_cpus() -> bool {
    std::thread::available_parallelism().is_ok_and(|cpus| cpus.get() >= 4)
}

pub(crate) fn has_five_logical_cpus_for_jsonl_parquet(test_name: &str) -> bool {
    let enough = std::thread::available_parallelism().is_ok_and(|cpus| cpus.get() >= 5);
    if !enough {
        let _ = writeln!(
            std::io::stderr(),
            "skipping {test_name}: JSONL to Parquet reads in parallel only with five logical CPUs"
        );
    }
    enough
}

pub(crate) fn run_child(
    test_name: &str,
    extra_env: &[(&str, &str)],
    input: &Path,
    output: &Path,
    expect_rows: Option<u64>,
) {
    let result = run_child_output(test_name, extra_env, input, output, expect_rows);
    assert!(
        crate::common::passed_one_test(&result),
        "conversion child failed for {test_name} with env {extra_env:?}\n{}",
        String::from_utf8_lossy(&result.stderr)
    );
}

pub(crate) fn run_child_output(
    test_name: &str,
    extra_env: &[(&str, &str)],
    input: &Path,
    output: &Path,
    expect_rows: Option<u64>,
) -> Output {
    let exe = env::current_exe().expect("test binary path");
    let mut cmd = Command::new(exe);
    cmd.arg("--exact")
        .arg(test_name)
        .arg("--include-ignored")
        .arg("--nocapture")
        .env(CHILD, "1")
        .env(INPUT_KEY, input)
        .env(OUTPUT_KEY, output);
    for (key, _) in env::vars_os() {
        if key.to_string_lossy().starts_with("IQLEB_TEXT_PARALLEL_") {
            cmd.env_remove(key);
        }
    }
    cmd.env("IQLEB_CPU_BUDGET", "4")
        .env("IQLEB_MEMORY_BUDGET_MB", "2048");
    for (k, v) in extra_env {
        cmd.env(k, v);
    }
    if let Some(rows) = expect_rows {
        cmd.env(EXPECT_ROWS_KEY, rows.to_string());
    }
    cmd.output().expect("spawn conversion child")
}

pub(crate) fn missing_parallel_marker(test_name: &str) -> bool {
    assert!(
        !has_four_logical_cpus(),
        "{test_name}: parallel text reader left no marker"
    );
    let _ = writeln!(
        std::io::stderr(),
        "skipping {test_name}: parallel text reader needs four logical CPUs"
    );
    false
}

pub(crate) fn run_parallel_child(
    test_name: &str,
    extra_env: &[(&str, &str)],
    input: &Path,
    output: &Path,
    expect_rows: Option<u64>,
) -> bool {
    let marker = output.with_extension("parallel-workers");
    let marker_text = marker.to_str().expect("parallel reader marker path");
    let mut env = extra_env.to_vec();
    env.push((MARKER_KEY, marker_text));
    let result = run_child_output(test_name, &env, input, output, expect_rows);
    if crate::common::passed_one_test(&result) {
        if !marker.exists() {
            return missing_parallel_marker(test_name);
        }
        let jobs: usize = fs::read_to_string(&marker)
            .expect("parallel reader marker")
            .trim()
            .parse()
            .expect("parallel reader worker count");
        assert!(jobs >= 2, "parallel reader used only {jobs} workers");
        true
    } else {
        let stderr = String::from_utf8_lossy(&result.stderr);
        panic!("conversion child failed for {test_name} with env {extra_env:?}\n{stderr}");
    }
}

pub(crate) fn assert_parallel_parity(
    test_name: &str,
    parallel_env: &[(&str, &str)],
    extra_env: &[(&str, &str)],
    input: &Path,
    extension: &str,
    rows: u64,
) -> Option<PathBuf> {
    let sequential_out = input.with_file_name(format!("sequential.{extension}"));
    let env = [FORCE_SEQUENTIAL, extra_env].concat();
    run_child(test_name, &env, input, &sequential_out, Some(rows));
    let parallel_out = input.with_file_name(format!("parallel.{extension}"));
    let env = [parallel_env, extra_env].concat();
    if !run_parallel_child(test_name, &env, input, &parallel_out, Some(rows)) {
        return None;
    }
    assert_eq!(
        fs::read(&sequential_out).unwrap(),
        fs::read(&parallel_out).unwrap(),
        "parallel and sequential reads must produce identical {extension} bytes"
    );
    Some(parallel_out)
}

pub(crate) fn run_parallel_failure_child(
    test_name: &str,
    extra_env: &[(&str, &str)],
    input: &Path,
    output: &Path,
    expect_rows: Option<u64>,
) -> bool {
    let marker = output.with_extension("parallel-workers");
    let marker_text = marker.to_str().expect("parallel reader marker path");
    let mut env = extra_env.to_vec();
    env.push((MARKER_KEY, marker_text));
    let result = run_child_output(test_name, &env, input, output, expect_rows);
    if crate::common::passed_one_test(&result) {
        true
    } else if result.status.code() == Some(42) {
        missing_parallel_marker(test_name)
    } else {
        let stderr = String::from_utf8_lossy(&result.stderr);
        panic!("conversion child failed for {test_name} with env {extra_env:?}\n{stderr}");
    }
}

pub(crate) fn child_options(output: &Path) -> ConvertOptions {
    ConvertOptions {
        to: output
            .extension()
            .and_then(|extension| extension.to_str())
            .and_then(OutputFormat::from_extension)
            .expect("output extension names a format"),
        ..Default::default()
    }
}

pub(crate) fn child_convert() {
    let (input, output) = child_paths();
    let mut options = child_options(&output);
    if env::var(DIALECT_KEY).as_deref() == Ok("single-quote") {
        options.csv = CsvOptions {
            quote: Some(b'\''),
            escape: Some(b'\\'),
            comment: Some(b'#'),
            all_strings: true,
            ..Default::default()
        };
    }
    let report = convert(&input, &output, &options, |_| {}).expect("child conversion succeeds");
    if let Ok(expect) = env::var(EXPECT_ROWS_KEY) {
        let expect: u64 = expect.parse().unwrap();
        assert_eq!(report.rows, expect, "row count must survive the split");
    }
    if let Ok(expect) = env::var(EXPECT_NOTE_KEY) {
        assert_eq!(report.notes.len(), 1, "{:?}", report.notes);
        assert!(report.notes[0].contains(&expect), "{}", report.notes[0]);
    }
    if let Ok(expect) = env::var(EXPECT_MARKER_KEY) {
        let marker = PathBuf::from(env::var(MARKER_KEY).expect("marker path"));
        match expect.as_str() {
            "absent" => assert!(!marker.exists(), "sequential fallback created a marker"),
            other => panic!("unknown marker expectation {other:?}"),
        }
    }
}

pub(crate) fn write_csv_with_quoted_newlines(path: &Path) -> u64 {
    write_delimited_with_quoted_newlines(path, ',')
}

pub(crate) fn write_delimited_with_quoted_newlines(path: &Path, d: char) -> u64 {
    let mut w = fs::File::create(path).unwrap();
    writeln!(w, "id{d}note{d}value").unwrap();
    let rows = 500u64;
    for i in 0..rows {
        if i % 3 == 0 {
            writeln!(
                w,
                "{i}{d}\"line one{d} with the delimiter\nline two{d} \"\"quoted\"\" inside\nline three\"{d}{}",
                i * 2
            )
            .unwrap();
        } else {
            writeln!(w, "{i}{d}plain-note-{i}{d}{}", i * 2).unwrap();
        }
    }
    rows
}
