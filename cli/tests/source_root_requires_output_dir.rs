use crate::common::{run_in, stderr_of, write_file};
use std::path::Path;
use std::process::Output;

const CSV: &str = "a,b\n1,x\n";

fn assert_missing_output_dir(output: &Output, dir: &Path) {
    assert_eq!(output.status.code(), Some(2), "{}", stderr_of(output));
    assert!(
        stderr_of(output).contains("required arguments were not provided:\n  --output-dir"),
        "{}",
        stderr_of(output)
    );
    assert!(output.stdout.is_empty());
    assert!(!dir.join("out.json").exists());
}

#[test]
fn file_input_with_output_and_source_root_is_a_usage_error() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("src");
    std::fs::create_dir(&source).unwrap();
    write_file(&source, "a.csv", CSV);
    let output = run_in(
        dir.path(),
        &[
            "convert",
            "src/a.csv",
            "--source-root",
            "src",
            "-o",
            "out.json",
        ],
    );
    assert_missing_output_dir(&output, dir.path());
}

#[test]
fn stdin_with_source_root_to_a_file_or_stdout_is_a_usage_error() {
    let dir = tempfile::tempdir().unwrap();
    for destination in ["out.json", "-"] {
        let output = run_in(
            dir.path(),
            &[
                "convert",
                "-",
                "--from",
                "csv",
                "--to",
                "json",
                "--source-root",
                "src",
                "-o",
                destination,
            ],
        );
        assert_missing_output_dir(&output, dir.path());
    }
}

#[test]
fn source_root_with_output_dir_is_unchanged() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("src/nested");
    std::fs::create_dir_all(&source).unwrap();
    write_file(&source, "a.csv", CSV);
    let output = run_in(
        dir.path(),
        &[
            "convert",
            "src/nested/a.csv",
            "--source-root",
            "src",
            "--output-dir",
            "out",
            "--to",
            "json",
        ],
    );
    assert!(output.status.success(), "{}", stderr_of(&output));
    assert!(dir.path().join("out/nested/a.json").is_file());
}
