use crate::common::{iqleb, run_with_stdin, stderr_of, stdout_of, write_file};

const ROWLESS_CSV: &str = "a,b\n";
const FAILED: &str = "Verification failed";

#[test]
fn a_batch_job_whose_output_fails_the_count_check_is_reported_failed() {
    let dir = tempfile::tempdir().unwrap();
    let a = write_file(dir.path(), "a.csv", ROWLESS_CSV);
    let b = write_file(dir.path(), "b.csv", ROWLESS_CSV);
    let result = iqleb()
        .args([
            "convert", "--verify", "--to", "jsonl", "--json", "--jobs", "1",
        ])
        .args([&a, &b])
        .output()
        .unwrap();
    assert!(!result.status.success(), "{}", stdout_of(&result));
    let summary: serde_json::Value = serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(summary["converted"], 0, "{summary}");
    assert_eq!(summary["failed"], 2, "{summary}");
    for entry in summary["results"].as_array().unwrap() {
        assert_eq!(entry["errorKind"], "verify-read-failed", "{entry}");
        assert!(entry["error"].as_str().unwrap().contains(FAILED), "{entry}");
    }
}

#[test]
fn piped_input_whose_output_fails_the_count_check_is_reported_failed() {
    let dir = tempfile::tempdir().unwrap();
    let output = dir.path().join("piped.jsonl");
    let result = run_with_stdin(
        &[
            "convert",
            "-",
            "--from",
            "csv",
            "--verify",
            "-o",
            output.to_str().unwrap(),
        ],
        ROWLESS_CSV,
    );
    assert_eq!(result.status.code(), Some(1), "{}", stderr_of(&result));
    assert!(
        stderr_of(&result).contains(FAILED),
        "{}",
        stderr_of(&result)
    );
}
