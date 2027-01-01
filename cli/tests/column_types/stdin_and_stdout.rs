use super::support::*;
use crate::common::{run_with_stdin, stderr_of, stdout_of, write_file};

#[test]
fn stdin_and_stdout_routes_keep_raw_text_through_fallback() {
    let dir = tempfile::tempdir().unwrap();
    let to_stdout = run_with_stdin(
        &[
            "convert",
            "-",
            "--from",
            "csv",
            "--to",
            "jsonl",
            "--column-type",
            "qty=int64",
        ],
        INVALID_VALUE,
    );
    assert!(to_stdout.status.success(), "{}", stderr_of(&to_stdout));
    assert_eq!(
        stdout_of(&to_stdout),
        "{\"id\":\"001\",\"qty\":\"x\"}\n{\"id\":\"002\",\"qty\":\"2\"}\n"
    );
    assert!(stderr_of(&to_stdout).contains("declared Int64"));

    let out = dir.path().join("piped.parquet");
    let to_file = run_with_stdin(
        &[
            "convert",
            "-",
            "--from",
            "csv",
            "-o",
            out.to_str().unwrap(),
            "--column-type",
            "qty=int64",
            "--column-type",
            "id=text",
        ],
        INVALID_VALUE,
    );
    assert!(to_file.status.success(), "{}", stderr_of(&to_file));
    assert_eq!(arrow_types(&out), ["Utf8", "Utf8"]);

    let input = write_file(dir.path(), "data.csv", INVALID_VALUE);
    let file_to_stdout = run(&[
        "convert",
        input.to_str().unwrap(),
        "-o",
        "-",
        "--to",
        "jsonl",
        "--column-type",
        "id=text",
        "--column-type",
        "qty=int64",
    ]);
    assert!(
        file_to_stdout.status.success(),
        "{}",
        stderr_of(&file_to_stdout)
    );
    assert_eq!(
        stdout_of(&file_to_stdout),
        "{\"id\":\"001\",\"qty\":\"x\"}\n{\"id\":\"002\",\"qty\":\"2\"}\n"
    );
}

#[test]
fn stdin_refuses_non_delimited_input_before_writing() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("out.csv");
    let output = run_with_stdin(
        &[
            "convert",
            "-",
            "--from",
            "json",
            "-o",
            out.to_str().unwrap(),
            "--column-type",
            "id=text",
        ],
        "[{\"id\":1}]",
    );
    assert_eq!(output.status.code(), Some(1));
    assert!(
        stderr_of(&output).contains("only apply to delimited text"),
        "{}",
        stderr_of(&output)
    );
    assert!(!out.exists());
}
