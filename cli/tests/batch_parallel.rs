use crate::batch_support::CSV;
use crate::common::{iqleb, run_on, run_on_last, stderr_of, stdout_of, write_file};

#[test]
fn memory_refusal_does_not_abort_a_sibling_with_a_smaller_working_set() {
    let dir = tempfile::tempdir().unwrap();
    let seed = write_file(dir.path(), "seed.csv", CSV);
    let parquet = dir.path().join("seed.parquet");
    let made = run_on(&["convert"], &seed);
    assert!(made.status.success(), "{}", stderr_of(&made));
    let rejected = write_file(
        dir.path(),
        "rejected.csv",
        CSV.repeat(65_536 / CSV.len() + 1),
    );
    let output_dir = dir.path().join("out");
    std::fs::create_dir(&output_dir).unwrap();
    let result = iqleb()
        .args(["convert", "--json", "--jobs", "8", "--output-dir"])
        .arg(&output_dir)
        .args([&rejected, &parquet])
        .env("IQLEB_CPU_BUDGET", "1")
        .env("IQLEB_MEMORY_BUDGET_MB", "128")
        .output()
        .unwrap();
    assert!(!result.status.success());
    let summary: serde_json::Value = serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(summary["failed"], 1);
    assert_eq!(summary["converted"], 1);
    assert!(!output_dir.join("rejected.parquet").exists());
    assert_eq!(
        std::fs::read(output_dir.join("seed.csv")).unwrap(),
        CSV.as_bytes()
    );
}

#[test]
fn converts_multiple_inputs_in_parallel() {
    let dir = tempfile::tempdir().expect("tempdir");
    let a = write_file(dir.path(), "a.csv", CSV);
    let b = write_file(dir.path(), "b.csv", CSV);
    let c = write_file(dir.path(), "c.csv", CSV);

    let output = iqleb()
        .args(["convert", "--jobs", "2"])
        .args([&a, &b, &c])
        .output()
        .expect("run iqleb");

    assert!(output.status.success(), "stderr: {}", stderr_of(&output));
    for name in ["a.parquet", "b.parquet", "c.parquet"] {
        assert!(dir.path().join(name).is_file(), "{name} should exist");
    }
    let stdout = stdout_of(&output);
    assert!(
        stdout.contains("a.csv"),
        "per-file line for a.csv: {stdout}"
    );
    assert!(stdout.contains("3 files converted"), "summary: {stdout}");
}

#[test]
fn one_failure_does_not_stop_the_batch() {
    let dir = tempfile::tempdir().expect("tempdir");
    let good = write_file(dir.path(), "good.csv", CSV);
    let bad = write_file(dir.path(), "bad.foo", "not a data file");

    let output = iqleb()
        .arg("convert")
        .args([&good, &bad])
        .output()
        .expect("run iqleb");

    assert!(
        !output.status.success(),
        "batch with a failure exits non-zero"
    );
    assert!(
        dir.path().join("good.parquet").is_file(),
        "good file still converts"
    );
    let stderr = stderr_of(&output);
    assert!(
        stderr.contains("bad.foo"),
        "failure names the file: {stderr}"
    );
    assert!(
        stderr.contains("1 of 2 conversions failed"),
        "summary: {stderr}"
    );
}

#[test]
fn single_input_flow_is_unchanged() {
    let dir = tempfile::tempdir().expect("tempdir");
    let a = write_file(dir.path(), "a.csv", CSV);
    let out = dir.path().join("renamed.parquet");

    let output = run_on_last(&["convert"], &a, &["-o"], &out);

    assert!(output.status.success(), "stderr: {}", stderr_of(&output));
    assert!(out.is_file());
    let stdout = stdout_of(&output);
    assert!(stdout.contains("renamed.parquet"), "outcome line: {stdout}");
    assert!(stdout.contains("2 rows"), "row count: {stdout}");
}

#[test]
fn parquet_bytes_are_identical_across_explicit_job_counts() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut csv = String::from("id,name,score\n");
    for id in 0..5_000 {
        csv.push_str(&format!("{id},name-{},{}\n", id % 7, id as f64 / 3.0));
    }
    let input = write_file(dir.path(), "data.csv", &csv);
    let mut reference: Option<Vec<u8>> = None;

    for jobs in ["1", "4"] {
        let output_path = dir.path().join(format!("jobs-{jobs}.parquet"));
        let output = run_on_last(
            &[
                "convert",
                "--to",
                "parquet",
                "--codec",
                "zstd:22",
                "--row-group-size",
                "1024",
                "--jobs",
                jobs,
            ],
            &input,
            &["-o"],
            &output_path,
        );

        assert!(output.status.success(), "stderr: {}", stderr_of(&output));
        let bytes = std::fs::read(&output_path).expect("read Parquet output");
        if let Some(expected) = &reference {
            assert_eq!(expected, &bytes, "bytes differ at --jobs {jobs}");
        } else {
            reference = Some(bytes);
        }
    }
}
