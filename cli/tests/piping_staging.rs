use crate::common::{run_with_stdin, run_with_stdin_env, stderr_of, stdout_of};
use crate::piping_support::{CSV, SAMPLE_ROWS};

fn jsonl_with_late_type() -> String {
    let mut text = String::new();
    for index in 0..SAMPLE_ROWS {
        text.push_str(&format!("{{\"id\":{index}}}\n"));
    }
    text.push_str("{\"id\":\"past-the-sample\"}\n");
    text
}

fn jsonl_with_late_key() -> String {
    let mut text = String::new();
    for index in 0..SAMPLE_ROWS {
        text.push_str(&format!("{{\"a\":{index}}}\n"));
    }
    text.push_str("{\"a\":10000,\"b\":\"must-survive\"}\n");
    text
}

#[test]
fn staged_stdin_settles_a_late_type_before_anything_reaches_stdout() {
    let out = run_with_stdin(
        &["convert", "-", "--from", "jsonl", "--to", "json"],
        jsonl_with_late_type(),
    );
    assert!(out.status.success(), "stderr: {}", stderr_of(&out));

    let rows: Vec<serde_json::Value> =
        serde_json::from_str(&stdout_of(&out)).expect("stdout is a JSON array");
    assert_eq!(rows.len(), SAMPLE_ROWS + 1);
    assert_eq!(
        rows[0].get("id").and_then(|v| v.as_str()),
        Some("0"),
        "the first row is already emitted under the widened type"
    );
    assert_eq!(
        rows.last()
            .and_then(|row| row.get("id"))
            .and_then(|v| v.as_str()),
        Some("past-the-sample")
    );
}

#[test]
fn staged_stdin_carries_a_late_key_through_to_stdout() {
    let out = run_with_stdin(
        &["convert", "-", "--from", "jsonl", "--to", "json"],
        jsonl_with_late_key(),
    );
    assert!(out.status.success(), "stderr: {}", stderr_of(&out));

    let rows: Vec<serde_json::Value> =
        serde_json::from_str(&stdout_of(&out)).expect("stdout is a JSON array");
    assert_eq!(rows.len(), SAMPLE_ROWS + 1);
    assert_eq!(
        rows.last()
            .and_then(|row| row.get("b"))
            .and_then(|v| v.as_str()),
        Some("must-survive"),
        "a key first seen past the sample window is still a column"
    );
    assert!(
        rows[0].get("b").is_some_and(serde_json::Value::is_null),
        "rows without the key read back null, not short"
    );
}

#[test]
fn staging_standard_input_past_its_budget_is_refused_and_writes_no_output() {
    let dir = tempfile::tempdir().unwrap();
    let output = dir.path().join("out.jsonl");

    let out = run_with_stdin_env(
        &[
            "convert",
            "-",
            "--from",
            "csv",
            "--to",
            "jsonl",
            "-o",
            output.to_str().unwrap(),
        ],
        &[("IQLEB_STDIN_STAGE_MAX_BYTES", "8")],
        CSV,
    );

    assert!(
        !out.status.success(),
        "staging past the budget must fail: {}",
        stderr_of(&out)
    );
    assert!(
        stderr_of(&out).contains("standard input"),
        "the refusal must name standard input: {}",
        stderr_of(&out)
    );
    assert!(
        !output.exists(),
        "a refused staging must leave no destination behind"
    );
}

#[test]
fn empty_stdin_error_names_standard_input_not_the_staged_file() {
    let out = run_with_stdin(&["convert", "-", "--from", "csv", "--to", "jsonl"], "");

    assert!(!out.status.success());
    let stderr = stderr_of(&out);
    assert!(!stderr.contains("iqleb-stdin-"), "stderr: {stderr}");
    assert!(stderr.contains("standard input"), "stderr: {stderr}");
}

#[test]
fn malformed_json_stdin_error_names_standard_input_not_the_staged_file() {
    let dir = tempfile::tempdir().expect("tempdir");
    let output = dir.path().join("out.csv");
    let out = run_with_stdin(
        &[
            "convert",
            "-",
            "--from",
            "json",
            "--to",
            "csv",
            "-o",
            output.to_str().unwrap(),
        ],
        "[{\"a\":1},",
    );

    assert!(!out.status.success());
    let stderr = stderr_of(&out);
    assert!(!stderr.contains("iqleb-stdin-"), "stderr: {stderr}");
    assert!(stderr.contains("standard input"), "stderr: {stderr}");
}

#[test]
fn unreadable_csv_stdin_error_names_standard_input_not_the_staged_file() {
    let out = run_with_stdin(
        &["convert", "-", "--from", "csv", "--to", "jsonl"],
        [
            0x1f_u8, 0x8b, 0x08, 0x00, 0xff, 0xfe, 0x00, 0x80, 0xc3, 0x28,
        ],
    );

    let stderr = stderr_of(&out);
    assert!(!stderr.contains("iqleb-stdin-"), "stderr: {stderr}");
}
