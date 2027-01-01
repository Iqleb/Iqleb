#![cfg(unix)]

use std::path::Path;
use std::process::Output;

use crate::common::{iqleb, listing, stderr_of, write_file};
use crate::piping_closed_stdout::run_with_closed_stdout;

fn leftovers(dir: &Path, marker: &str) -> Vec<String> {
    let mut names = listing(dir);
    names.retain(|name| name.contains(marker));
    names
}

#[cfg(target_os = "linux")]
fn run_on_full_device(dir: &Path, args: &[&str]) -> Output {
    let full = std::fs::OpenOptions::new()
        .write(true)
        .open("/dev/full")
        .unwrap();
    iqleb()
        .current_dir(dir)
        .args(args)
        .stdout(full)
        .output()
        .unwrap()
}

#[cfg(not(target_os = "linux"))]
fn run_on_full_device(dir: &Path, args: &[&str]) -> Output {
    use std::io::Write;
    use std::os::fd::OwnedFd;
    use std::os::unix::net::UnixStream;

    let (mut full, _unread) = UnixStream::pair().unwrap();
    full.set_nonblocking(true).unwrap();
    for chunk in [&[0u8; 4096][..], &[0u8]] {
        while matches!(full.write(chunk), Ok(1..)) {}
    }
    iqleb()
        .current_dir(dir)
        .args(args)
        .stdout(OwnedFd::from(full))
        .output()
        .unwrap()
}

#[test]
fn json_summary_to_a_full_device_still_fails_the_run() {
    let dir = tempfile::tempdir().unwrap();

    let output = run_on_full_device(dir.path(), &["convert", "missing.csv", "--json"]);

    assert_eq!(output.status.code(), Some(1), "{}", stderr_of(&output));
}

fn assert_full_device_fails(args: &[&str]) {
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "a.csv", "id,name\n1,a\n");

    let output = run_on_full_device(dir.path(), args);

    assert_eq!(output.status.code(), Some(1), "{}", stderr_of(&output));
    assert!(stderr_of(&output).contains("iqleb couldn't write to standard output."));
}

#[test]
fn inspect_to_a_full_device_exits_nonzero() {
    assert_full_device_fails(&["inspect", "a.csv"]);
}

#[test]
fn inspect_json_to_a_full_device_exits_nonzero() {
    assert_full_device_fails(&["inspect", "a.csv", "--json"]);
}

#[test]
fn formats_to_a_full_device_exits_nonzero() {
    assert_full_device_fails(&["formats"]);
}

#[test]
fn formats_json_to_a_full_device_exits_nonzero() {
    assert_full_device_fails(&["formats", "--json"]);
}

#[test]
fn successful_conversion_to_a_full_device_exits_nonzero() {
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "a.csv", "id,name\n1,a\n");

    let output = run_on_full_device(dir.path(), &["convert", "a.csv"]);

    assert_eq!(output.status.code(), Some(1), "{}", stderr_of(&output));
    assert!(dir.path().join("a.parquet").exists());
}

#[test]
fn a_batch_whose_reader_closed_still_converts_every_input_and_reports_failures() {
    let dir = tempfile::tempdir().unwrap();
    let names: Vec<String> = (1..=8).map(|i| format!("f{i}.csv")).collect();
    for name in &names {
        write_file(dir.path(), name, "id,name\n1,a\n2,b\n");
    }

    let output = run_with_closed_stdout(
        iqleb()
            .current_dir(dir.path())
            .arg("convert")
            .args(&names)
            .args(["missing.csv", "--jobs", "1"]),
        b"",
    );

    assert_eq!(output.status.code(), Some(1), "{}", stderr_of(&output));
    assert!(stderr_of(&output).contains("missing.csv"));
    for i in 1..=8 {
        assert!(dir.path().join(format!("f{i}.parquet")).exists(), "f{i}");
    }
    assert_eq!(leftovers(dir.path(), ".iqleb-tmp"), Vec::<String>::new());
}

#[test]
fn a_successful_batch_whose_reader_closed_exits_zero() {
    let dir = tempfile::tempdir().unwrap();
    let names: Vec<String> = (1..=4).map(|i| format!("g{i}.csv")).collect();
    for name in &names {
        write_file(dir.path(), name, "id,name\n1,a\n");
    }

    let output = run_with_closed_stdout(
        iqleb()
            .current_dir(dir.path())
            .arg("convert")
            .args(&names)
            .args(["--jobs", "2"]),
        b"",
    );

    assert_eq!(output.status.code(), Some(0), "{}", stderr_of(&output));
    for i in 1..=4 {
        assert!(dir.path().join(format!("g{i}.parquet")).exists(), "g{i}");
    }
    assert_eq!(leftovers(dir.path(), ".iqleb-tmp"), Vec::<String>::new());
}

#[test]
fn stdin_conversion_with_closed_stdout_removes_its_staged_copy() {
    let dir = tempfile::tempdir().unwrap();
    let tmp = tempfile::tempdir().unwrap();

    let output = run_with_closed_stdout(
        iqleb()
            .current_dir(dir.path())
            .env("TMPDIR", tmp.path())
            .args(["convert", "-", "--from", "csv", "-o", "out.parquet"]),
        b"id,name\n1,a\n2,b\n",
    );

    assert_eq!(output.status.code(), Some(0), "{}", stderr_of(&output));
    assert!(dir.path().join("out.parquet").exists());
    assert_eq!(leftovers(tmp.path(), "iqleb-stdin-"), Vec::<String>::new());
}
