use crate::common::{big_csv, iqleb, no_staging_file_remains, run_between, stderr_of, write_file};
use crate::piping_support::SAMPLE_ROWS;

pub(crate) fn run_with_closed_stdout(
    command: &mut std::process::Command,
    stdin: &[u8],
) -> std::process::Output {
    use std::io::Write;
    use std::process::Stdio;

    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn iqleb");
    drop(child.stdout.take());
    let mut pipe = child.stdin.take().unwrap();
    let _ = pipe.write_all(stdin);
    drop(pipe);
    child.wait_with_output().unwrap()
}

#[test]
fn file_to_stdout_with_the_reader_closed_exits_zero_and_silent() {
    let dir = tempfile::tempdir().unwrap();
    let csv = write_file(dir.path(), "people.csv", big_csv());

    let out = run_with_closed_stdout(
        iqleb()
            .args(["convert"])
            .arg(&csv)
            .args(["--to", "jsonl", "-o", "-"]),
        b"",
    );

    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr_of(&out));
    assert_eq!(stderr_of(&out), "");
}

#[test]
fn stdin_to_stdout_with_the_reader_closed_exits_zero_and_removes_its_staged_copy() {
    let tmp = tempfile::tempdir().unwrap();

    let out = run_with_closed_stdout(
        iqleb()
            .env("TMPDIR", tmp.path())
            .env("TEMP", tmp.path())
            .env("TMP", tmp.path())
            .args(["convert", "-", "--from", "csv", "--to", "jsonl", "-o", "-"]),
        big_csv().as_bytes(),
    );

    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr_of(&out));
    assert_eq!(stderr_of(&out), "");
    assert!(no_staging_file_remains(tmp.path()));
}

#[test]
fn a_stdout_failure_reports_the_error_without_promising_a_rollback() {
    let dir = tempfile::tempdir().unwrap();
    let mut text = String::from("n\n");
    for index in 0..SAMPLE_ROWS {
        text.push_str(&format!("{index}\n"));
    }
    text.push_str("boom\n");
    let csv = write_file(dir.path(), "late.csv", text);

    let out = run_between(&["convert"], &csv, &["--to", "jsonl", "-o", "-"]);

    assert!(
        !out.status.success(),
        "a delimited late type still fails here"
    );
    let stderr = stderr_of(&out);
    assert!(
        stderr.contains("can't be withdrawn"),
        "the message names the real constraint — emitted bytes, not an unrewindable input: {stderr}"
    );
    assert!(
        !stderr.contains("rewound"),
        "the input is staged and replayable; only the output is irreversible: {stderr}"
    );
}

#[test]
fn a_stdout_failure_before_any_byte_is_written_does_not_claim_bytes_were_written() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("latin.db");
    rusqlite::Connection::open(&db)
        .unwrap()
        .execute_batch(
            "CREATE TABLE people(id INTEGER, name TEXT); \
             INSERT INTO people VALUES (1, CAST(X'436166E9' AS TEXT));",
        )
        .unwrap();

    let out = run_between(&["convert"], &db, &["--to", "csv", "-o", "-"]);

    assert!(!out.status.success());
    assert!(out.stdout.is_empty());
    let stderr = stderr_of(&out);
    assert!(stderr.contains("doesn't fit"), "{stderr}");
    assert!(!stderr.contains("already written"), "{stderr}");
}
