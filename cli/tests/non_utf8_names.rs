#![cfg(unix)]

use crate::common::{iqleb, stderr_of, stdout_of};
use serde_json::Value;
use std::ffi::OsStr;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::process::Output;

fn named(dir: &Path, name: &[u8], content: &str) -> PathBuf {
    let path = dir.join(OsStr::from_bytes(name));
    std::fs::write(&path, content).unwrap();
    path
}

fn run(dir: &Path, inputs: &[&Path], args: &[&str]) -> Output {
    iqleb()
        .current_dir(dir)
        .arg("convert")
        .args(inputs.iter().map(|input| input.file_name().unwrap()))
        .args(args)
        .arg("--json")
        .output()
        .expect("run iqleb")
}

fn results(output: &Output) -> Vec<Value> {
    let summary: Value = serde_json::from_str(&stdout_of(output)).expect("json summary");
    summary["results"].as_array().unwrap().clone()
}

fn field<'a>(result: &'a Value, name: &str) -> &'a str {
    result[name].as_str().unwrap()
}

#[cfg(target_os = "linux")]
fn by_input<'a>(results: &'a [Value], input: &str) -> &'a Value {
    results
        .iter()
        .find(|result| field(result, "input") == input)
        .unwrap_or_else(|| panic!("no result for {input}: {results:?}"))
}

#[cfg(target_os = "linux")]
#[test]
fn two_inputs_differing_in_an_invalid_byte_get_distinct_names() {
    let dir = tempfile::tempdir().unwrap();
    let first = named(dir.path(), b"bad\xffname.csv", "a\n1\n");
    let second = named(dir.path(), b"bad\xfename.csv", "a\n2\n");
    let output = run(
        dir.path(),
        &[&first, &second],
        &["--to", "json", "--output-dir", "out"],
    );
    assert!(output.status.success(), "{}", stderr_of(&output));
    let results = results(&output);
    let ff = by_input(&results, "bad\\xffname.csv");
    let fe = by_input(&results, "bad\\xfename.csv");
    assert_eq!(field(ff, "output"), "out/bad\\xffname.json");
    assert_eq!(field(fe, "output"), "out/bad\\xfename.json");
    assert!(dir
        .path()
        .join(OsStr::from_bytes(b"out/bad\xffname.json"))
        .exists());
    assert!(dir
        .path()
        .join(OsStr::from_bytes(b"out/bad\xfename.json"))
        .exists());
}

#[cfg(target_os = "linux")]
#[test]
fn explicit_output_path_is_escaped() {
    let dir = tempfile::tempdir().unwrap();
    let input = named(dir.path(), b"in\xff.csv", "a\n1\n");
    let output = iqleb()
        .current_dir(dir.path())
        .arg("convert")
        .arg(input.file_name().unwrap())
        .args(["--to", "json", "-o"])
        .arg(OsStr::from_bytes(b"o\xfe.json"))
        .arg("--json")
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", stderr_of(&output));
    let results = results(&output);
    assert_eq!(field(&results[0], "input"), "in\\xff.csv");
    assert_eq!(field(&results[0], "output"), "o\\xfe.json");
}

#[test]
fn valid_utf8_names_are_reported_unchanged() {
    let dir = tempfile::tempdir().unwrap();
    let plain = named(dir.path(), "caf\u{e9} back\\slash.csv".as_bytes(), "a\n1\n");
    let output = run(dir.path(), &[&plain], &["--to", "json"]);
    assert!(output.status.success(), "{}", stderr_of(&output));
    let results = results(&output);
    assert_eq!(field(&results[0], "input"), "caf\u{e9} back\\slash.csv");
    assert_eq!(field(&results[0], "output"), "caf\u{e9} back\\slash.json");
}

#[cfg(target_os = "linux")]
#[test]
fn backslash_in_a_non_utf8_name_is_doubled() {
    let dir = tempfile::tempdir().unwrap();
    let input = named(dir.path(), b"a\\b\xff.csv", "a\n1\n");
    let output = run(dir.path(), &[&input], &["--to", "json"]);
    assert!(output.status.success(), "{}", stderr_of(&output));
    let results = results(&output);
    assert_eq!(field(&results[0], "input"), "a\\\\b\\xff.csv");
    assert_eq!(field(&results[0], "output"), "a\\\\b\\xff.json");
}

#[cfg(target_os = "linux")]
#[test]
fn skipped_result_is_escaped() {
    let dir = tempfile::tempdir().unwrap();
    let input = named(dir.path(), b"s\xff.csv", "a\n1\n");
    let args = ["--to", "json", "--skip-existing"];
    assert!(run(dir.path(), &[&input], &args).status.success());
    let output = run(dir.path(), &[&input], &args);
    let results = results(&output);
    assert_eq!(results[0]["status"], "skipped");
    assert_eq!(field(&results[0], "input"), "s\\xff.csv");
    assert_eq!(field(&results[0], "output"), "s\\xff.json");
}

#[cfg(target_os = "linux")]
#[test]
fn failed_result_is_escaped() {
    let dir = tempfile::tempdir().unwrap();
    let input = named(dir.path(), b"f\xff.csv", "a,b\n1\n2,3,4\n");
    let output = run(dir.path(), &[&input], &["--to", "parquet"]);
    assert!(!output.status.success());
    let results = results(&output);
    assert_eq!(results[0]["status"], "failed");
    assert_eq!(field(&results[0], "input"), "f\\xff.csv");
    assert_eq!(field(&results[0], "output"), "f\\xff.parquet");
}

#[cfg(target_os = "linux")]
#[test]
fn text_summary_uses_the_same_escaped_names() {
    let dir = tempfile::tempdir().unwrap();
    let input = named(dir.path(), b"t\xff.csv", "a\n1\n");
    let output = iqleb()
        .current_dir(dir.path())
        .arg("convert")
        .arg(input.file_name().unwrap())
        .args(["--to", "json"])
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", stderr_of(&output));
    assert!(
        stdout_of(&output).starts_with("t\\xff.csv → t\\xff.json"),
        "{}",
        stdout_of(&output)
    );
}
