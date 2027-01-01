use crate::batch_support::CSV;
use crate::common::{run_args, run_on, run_on_two, stderr_of, stdout_of, write_file};

#[test]
fn json_batch_summary_reports_every_outcome() {
    let dir = tempfile::tempdir().expect("tempdir");
    let good = write_file(dir.path(), "good.csv", CSV);
    let bad = write_file(dir.path(), "bad.foo", "not a data file");

    let output = run_on_two(&["convert", "--json"], &good, &bad);

    assert!(!output.status.success());
    let value: serde_json::Value =
        serde_json::from_slice(&output.stdout).expect("stdout should be valid JSON");

    assert_eq!(value["total"], 2);
    assert_eq!(value["converted"], 1);
    assert_eq!(value["failed"], 1);
    assert_eq!(value["skipped"], 0);
    let results = value["results"].as_array().expect("results array");
    assert_eq!(results.len(), 2);
    let ok = results
        .iter()
        .find(|r| r["status"] == "converted")
        .expect("one converted entry");
    assert_eq!(ok["rows"], 2);
    assert!(ok["output"].as_str().unwrap().ends_with("good.parquet"));
    let failed = results
        .iter()
        .find(|r| r["status"] == "failed")
        .expect("one failed entry");
    assert!(failed["error"].as_str().unwrap().contains("bad.foo"));
    assert_eq!(stderr_of(&output).trim(), "1 of 2 conversions failed.");
}

#[test]
fn json_summary_reports_skipped_entries() {
    let dir = tempfile::tempdir().expect("tempdir");
    let a = write_file(dir.path(), "a.csv", CSV);
    std::fs::write(dir.path().join("a.parquet"), b"sentinel").unwrap();

    let output = run_on(&["convert", "--json", "--skip-existing"], &a);

    assert!(output.status.success(), "stderr: {}", stderr_of(&output));
    let value: serde_json::Value =
        serde_json::from_slice(&output.stdout).expect("stdout should be valid JSON");
    assert_eq!(value["total"], 1);
    assert_eq!(value["skipped"], 1);
    assert_eq!(value["results"][0]["status"], "skipped");
    assert!(value["results"][0].get("rows").is_none());
}

#[test]
fn json_single_conversion_uses_the_same_summary_shape_as_a_batch() {
    let dir = tempfile::tempdir().expect("tempdir");
    let a = write_file(dir.path(), "a.csv", CSV);

    let output = run_on(&["convert", "--json"], &a);

    assert!(output.status.success(), "stderr: {}", stderr_of(&output));
    let value: serde_json::Value =
        serde_json::from_slice(&output.stdout).expect("stdout should be valid JSON");
    assert_eq!(value["total"], 1);
    assert_eq!(value["converted"], 1);
    assert_eq!(value["results"][0]["status"], "converted");
    assert_eq!(value["results"][0]["rows"], 2);
}

#[test]
fn json_single_conversion_failure_is_still_a_json_result_not_a_bare_error_line() {
    let dir = tempfile::tempdir().expect("tempdir");
    let bad = write_file(dir.path(), "bad.foo", "not a data file");

    let output = run_on(&["convert", "--json"], &bad);

    assert!(!output.status.success());
    let value: serde_json::Value = serde_json::from_slice(&output.stdout)
        .expect("stdout should be valid JSON even for a single failing input");
    assert_eq!(value["total"], 1);
    assert_eq!(value["failed"], 1);
    assert_eq!(value["converted"], 0);
    assert_eq!(value["results"][0]["status"], "failed");
    assert!(value["results"][0]["error"]
        .as_str()
        .unwrap()
        .contains("bad.foo"));
    assert_eq!(stderr_of(&output).trim(), "1 of 1 conversions failed.");
}

#[test]
fn json_single_failure_from_an_explicit_destination_is_still_a_json_result() {
    for (target, compression, destination, fragment) in [
        (
            "parquet",
            "gzip",
            "out.parquet",
            "only applies to tabular text outputs",
        ),
        (
            "tsv",
            "zstd",
            "out.tsv.gz",
            "conflicts with compressed destination",
        ),
    ] {
        let dir = tempfile::tempdir().expect("tempdir");
        let input = write_file(dir.path(), "a.csv", CSV);

        let output = run_on_two(
            &[
                "convert",
                "--json",
                "--to",
                target,
                "--output-compression",
                compression,
                "-o",
            ],
            dir.path().join(destination),
            &input,
        );

        assert!(!output.status.success());
        let value: serde_json::Value =
            serde_json::from_slice(&output.stdout).unwrap_or_else(|_| {
                panic!(
                    "stdout should be valid JSON for --output-compression {compression}, got {:?}",
                    stdout_of(&output)
                )
            });
        assert_eq!(value["total"], 1);
        assert_eq!(value["failed"], 1);
        assert_eq!(value["converted"], 0);
        assert_eq!(value["results"][0]["status"], "failed");
        assert!(
            value["results"][0]["error"]
                .as_str()
                .expect("a failed result carries an error string")
                .contains(fragment),
            "{}",
            value["results"][0]["error"]
        );
        assert_eq!(stderr_of(&output).trim(), "1 of 1 conversions failed.");
    }
}

#[test]
fn an_explicit_destination_rejecting_the_compression_keeps_its_plain_error() {
    let dir = tempfile::tempdir().expect("tempdir");
    let input = write_file(dir.path(), "a.csv", CSV);

    let output = run_on_two(
        &[
            "convert",
            "--to",
            "parquet",
            "--output-compression",
            "gzip",
            "-o",
        ],
        dir.path().join("out.parquet"),
        &input,
    );

    assert!(!output.status.success());
    assert!(output.stdout.is_empty(), "{}", stdout_of(&output));
    assert_eq!(
        stderr_of(&output).trim(),
        "--output-compression gzip only applies to tabular text outputs (CSV, TSV, PSV, delimited text, JSON, JSONL), not PARQUET."
    );
}

#[test]
fn non_json_single_conversion_failure_keeps_its_plain_stderr_message() {
    let dir = tempfile::tempdir().expect("tempdir");
    let bad = write_file(dir.path(), "bad.foo", "not a data file");

    let output = run_on(&["convert"], &bad);

    assert!(!output.status.success());
    assert!(output.stdout.is_empty(), "{}", stdout_of(&output));
    assert!(
        stderr_of(&output).contains("bad.foo")
            && stderr_of(&output).contains("unrecognized extension"),
        "non-JSON stderr must keep the specific message: {}",
        stderr_of(&output)
    );
}

#[test]
fn output_dir_cannot_be_combined_with_stdin_stdout_piping() {
    let output = run_args(&["convert", "-", "--from", "csv", "--output-dir", "/tmp"]);

    assert!(!output.status.success());
    assert!(stderr_of(&output).contains("--output-dir"));
}
