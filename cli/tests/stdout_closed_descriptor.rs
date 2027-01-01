#![cfg(unix)]

use std::path::Path;
use std::process::{Command, Output, Stdio};

use crate::common::{stderr_of, write_file};

const JSONL: &str = "{\"id\":1,\"name\":\"a\"}\n{\"id\":2,\"name\":\"b\"}\n";

fn closed(redirect: &str, dir: &Path, args: &[&str]) -> Output {
    Command::new("sh")
        .arg("-c")
        .arg(format!("exec \"$0\" \"$@\" {redirect}"))
        .arg(env!("CARGO_BIN_EXE_iqleb"))
        .args(args)
        .current_dir(dir)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .unwrap()
}

fn fixture() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "in.csv", "id,name\n1,a\n2,b\n");
    dir
}

fn assert_no_panic(out: &Output) {
    assert!(!stderr_of(out).contains("panicked"), "{}", stderr_of(out));
    assert!(
        !stderr_of(out).contains("unexpected internal error"),
        "{}",
        stderr_of(out)
    );
}

#[test]
fn closed_stdout_is_reopened_as_the_null_device_so_the_run_exits_zero() {
    let dir = fixture();
    for target in ["jsonl", "json", "tsv", "psv"] {
        let out = closed(
            ">&-",
            dir.path(),
            &["convert", "in.csv", "--to", target, "-o", "-"],
        );
        assert_eq!(out.status.code(), Some(0), "{target}: {}", stderr_of(&out));
        assert!(out.stdout.is_empty());
        assert_no_panic(&out);
    }
}

#[test]
fn closed_stdout_with_a_file_output_leaves_the_file_intact() {
    let dir = fixture();
    let out = closed(">&-", dir.path(), &["convert", "in.csv", "--to", "jsonl"]);
    assert_eq!(out.status.code(), Some(0), "{}", stderr_of(&out));
    assert_eq!(
        std::fs::read_to_string(dir.path().join("in.jsonl")).unwrap(),
        JSONL
    );
}

#[test]
fn closed_stdout_does_not_panic_any_command() {
    let dir = fixture();
    for args in [
        &["convert", "in.csv", "--to", "jsonl", "--dry-run"][..],
        &[
            "convert",
            "in.csv",
            "--to",
            "jsonl",
            "--json",
            "--overwrite",
        ],
        &["inspect", "in.csv"],
        &["inspect", "in.csv", "--json"],
        &["formats"],
        &["formats", "--json"],
    ] {
        for redirect in [">&-", ">&- 2>&-"] {
            let out = closed(redirect, dir.path(), args);
            assert_eq!(
                out.status.code(),
                Some(0),
                "{args:?} {redirect}: {}",
                stderr_of(&out)
            );
            assert_no_panic(&out);
        }
    }
}

#[test]
fn closed_stdout_still_reports_a_failing_conversion() {
    let dir = fixture();
    let out = closed(
        ">&-",
        dir.path(),
        &["convert", "missing.csv", "--to", "jsonl", "-o", "-"],
    );
    assert_eq!(out.status.code(), Some(1));
    assert_no_panic(&out);
}

#[test]
fn closed_standard_error_alone_keeps_the_data_flowing() {
    let dir = fixture();
    let out = closed(
        "2>&-",
        dir.path(),
        &["convert", "in.csv", "--to", "jsonl", "-o", "-"],
    );
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(String::from_utf8(out.stdout).unwrap(), JSONL);
}

#[test]
fn open_standard_output_still_receives_the_data() {
    let dir = fixture();
    let out = closed(
        "",
        dir.path(),
        &["convert", "in.csv", "--to", "jsonl", "-o", "-"],
    );
    assert_eq!(out.status.code(), Some(0), "{}", stderr_of(&out));
    assert!(stderr_of(&out).contains("→ stdout"));
    assert_eq!(String::from_utf8(out.stdout).unwrap(), JSONL);
}

#[cfg(target_os = "linux")]
#[test]
fn full_device_as_stdout_fails_the_data_write() {
    let dir = fixture();
    let full = std::fs::OpenOptions::new()
        .write(true)
        .open("/dev/full")
        .unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_iqleb"))
        .current_dir(dir.path())
        .args(["convert", "in.csv", "--to", "jsonl", "-o", "-"])
        .stdin(Stdio::null())
        .stdout(full)
        .stderr(Stdio::piped())
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1), "{}", stderr_of(&out));
    assert_no_panic(&out);
}

#[test]
fn binary_targets_to_stdout_are_refused_the_same_with_stdout_closed() {
    let dir = fixture();
    for target in ["parquet", "xlsx"] {
        let args = ["convert", "in.csv", "--to", target, "-o", "-"];
        let open = closed("", dir.path(), &args);
        let shut = closed(">&-", dir.path(), &args);
        assert_eq!(open.status.code(), Some(1));
        assert_eq!(shut.status.code(), Some(1));
        assert_eq!(stderr_of(&open), stderr_of(&shut));
    }
}
