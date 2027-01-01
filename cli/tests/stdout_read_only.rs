#![cfg(target_os = "linux")]

use std::fs::{File, OpenOptions};
use std::path::Path;
use std::process::{Output, Stdio};

use crate::common::{iqleb, stderr_of, write_file};

const LOST: &str = "iqleb couldn't write to standard output.";

fn read_only_stdout(dir: &Path) -> Stdio {
    let path = dir.join("ro.txt");
    std::fs::write(&path, b"").unwrap();
    Stdio::from(File::open(path).unwrap())
}

fn run(dir: &Path, args: &[&str], stdout: Stdio) -> Output {
    iqleb()
        .current_dir(dir)
        .args(args)
        .stdout(stdout)
        .output()
        .unwrap()
}

fn assert_lost(args: &[&str]) {
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "c.csv", "a,b\n1,2\n");
    let stdout = read_only_stdout(dir.path());
    let output = run(dir.path(), args, stdout);
    let stderr = stderr_of(&output);
    assert_eq!(output.status.code(), Some(1), "{stderr}");
    assert!(stderr.contains(LOST), "{stderr}");
    assert!(!stderr.contains("→ stdout"), "{stderr}");
    assert_eq!(std::fs::read(dir.path().join("ro.txt")).unwrap(), b"");
}

#[test]
fn convert_to_stdout_fails_when_stdout_is_read_only() {
    assert_lost(&["convert", "c.csv", "--to", "jsonl", "-o", "-"]);
}

#[test]
fn inspect_fails_when_stdout_is_read_only() {
    assert_lost(&["inspect", "c.csv"]);
}

#[test]
fn inspect_json_fails_when_stdout_is_read_only() {
    assert_lost(&["inspect", "c.csv", "--json"]);
}

#[test]
fn formats_fails_when_stdout_is_read_only() {
    assert_lost(&["formats"]);
}

#[test]
fn formats_json_fails_when_stdout_is_read_only() {
    assert_lost(&["formats", "--json"]);
}

#[test]
fn file_conversion_summary_fails_when_stdout_is_read_only() {
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "c.csv", "a,b\n1,2\n");
    let stdout = read_only_stdout(dir.path());
    let output = run(dir.path(), &["convert", "c.csv"], stdout);
    assert_eq!(output.status.code(), Some(1), "{}", stderr_of(&output));
    assert!(dir.path().join("c.parquet").exists());
}

#[test]
fn a_writable_file_receives_the_same_bytes() {
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "c.csv", "a,b\n1,2\n");
    let sink = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .open(dir.path().join("w.txt"))
        .unwrap();
    let output = run(
        dir.path(),
        &["convert", "c.csv", "--to", "jsonl", "-o", "-"],
        Stdio::from(sink),
    );
    assert_eq!(output.status.code(), Some(0), "{}", stderr_of(&output));
    assert_eq!(
        std::fs::read_to_string(dir.path().join("w.txt")).unwrap(),
        "{\"a\":1,\"b\":2}\n"
    );
}

#[test]
fn a_read_write_file_keeps_succeeding() {
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "c.csv", "a,b\n1,2\n");
    let sink = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(true)
        .open(dir.path().join("rw.txt"))
        .unwrap();
    let output = run(dir.path(), &["inspect", "c.csv"], Stdio::from(sink));
    assert_eq!(output.status.code(), Some(0), "{}", stderr_of(&output));
    assert!(!std::fs::read(dir.path().join("rw.txt")).unwrap().is_empty());
}

#[test]
fn the_null_device_keeps_succeeding() {
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "c.csv", "a,b\n1,2\n");
    for args in [
        &["convert", "c.csv", "--to", "jsonl", "-o", "-"][..],
        &["inspect", "c.csv"][..],
        &["formats", "--json"][..],
    ] {
        let write_only = OpenOptions::new().write(true).open("/dev/null").unwrap();
        let output = run(dir.path(), args, Stdio::from(write_only));
        assert_eq!(output.status.code(), Some(0), "{}", stderr_of(&output));
        let read_write = OpenOptions::new()
            .read(true)
            .write(true)
            .open("/dev/null")
            .unwrap();
        let output = run(dir.path(), args, Stdio::from(read_write));
        assert_eq!(output.status.code(), Some(0), "{}", stderr_of(&output));
    }
}

#[test]
fn a_run_that_writes_nothing_to_stdout_ignores_a_read_only_stdout() {
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "c.csv", "a,b\n1,2\n");
    let stdout = read_only_stdout(dir.path());
    let output = run(dir.path(), &["convert", "missing.csv"], stdout);
    assert!(!stderr_of(&output).contains(LOST), "{}", stderr_of(&output));
}
