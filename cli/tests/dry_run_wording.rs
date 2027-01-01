use crate::common::{iqleb, run_in, stderr_of, stdout_of, write_file};
use std::process::Output;

fn plan(dir: &std::path::Path, args: &[&str]) -> Output {
    iqleb()
        .current_dir(dir)
        .arg("convert")
        .args(args)
        .arg("--dry-run")
        .output()
        .unwrap()
}

#[test]
fn max_size_refusal_names_the_input_once_in_text() {
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "photo.png", b"not read by a plan");
    let output = plan(
        dir.path(),
        &["photo.png", "--to", "bmp", "--max-size", "1KB"],
    );
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(
        stdout_of(&output).lines().next().unwrap(),
        "photo.png: refused: --max-size only applies to JPEG output from an image, not BMP."
    );
}

#[test]
fn max_size_refusal_names_the_input_once_in_json() {
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "a.csv", "a,b\n1,2\n");
    let output = plan(dir.path(), &["a.csv", "--max-size", "1KB", "--json"]);
    assert_eq!(output.status.code(), Some(1));
    let value: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(
        value["results"][0]["error"],
        "--max-size only applies to JPEG output from an image, not from CSV input."
    );
}

#[test]
fn max_size_refusal_in_a_batch_plan_names_each_input_once() {
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "a.csv", "a,b\n1,2\n");
    write_file(dir.path(), "b.csv", "a,b\n1,2\n");
    let output = plan(dir.path(), &["a.csv", "b.csv", "--max-size", "1KB"]);
    let text = stdout_of(&output);
    assert!(text.contains("a.csv: refused: --max-size only"), "{text}");
    assert!(text.contains("b.csv: refused: --max-size only"), "{text}");
}

#[test]
fn trailing_separator_output_is_a_refused_entry_in_text() {
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "a.csv", "a,b\n1,2\n");
    let output = plan(dir.path(), &["a.csv", "-o", "out/"]);
    assert_eq!(output.status.code(), Some(1));
    let text = stdout_of(&output);
    assert!(
        text.contains("a.csv → out/: refused: -o 'out/' ends in a path separator"),
        "{text}"
    );
    assert!(
        text.contains("0 would convert, 0 would skip, 1 refused"),
        "{text}"
    );
    assert!(stderr_of(&output).contains("1 of 1 conversions would be refused."));
    assert!(!dir.path().join("out").exists());
}

#[test]
fn trailing_separator_output_is_a_refused_entry_in_json() {
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "a.csv", "a,b\n1,2\n");
    let output = plan(dir.path(), &["a.csv", "-o", "out/", "--json"]);
    assert_eq!(output.status.code(), Some(1));
    let value: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(value["plan"], 1);
    assert_eq!(value["refused"], 1);
    assert_eq!(value["results"][0]["input"], "a.csv");
    assert_eq!(value["results"][0]["status"], "refused");
    assert!(value["results"][0]["error"]
        .as_str()
        .unwrap()
        .starts_with("-o 'out/' ends in a path separator"));
}

#[test]
fn trailing_separator_output_matches_the_real_run_message() {
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "a.csv", "a,b\n1,2\n");
    let real = run_in(dir.path(), &["convert", "a.csv", "-o", "out/"]);
    let planned = plan(dir.path(), &["a.csv", "-o", "out/"]);
    assert!(stdout_of(&planned).contains(stderr_of(&real).trim_end()));
}

#[test]
fn trailing_separator_output_in_a_real_json_run_prints_a_failed_entry() {
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "a.csv", "a,b\n1,2\n");
    let output = run_in(dir.path(), &["convert", "a.csv", "-o", "out/", "--json"]);
    assert_eq!(output.status.code(), Some(1));
    let value: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(value["failed"], 1);
    assert!(value["results"][0]["error"]
        .as_str()
        .unwrap()
        .starts_with("-o 'out/' ends in a path separator"));
}
