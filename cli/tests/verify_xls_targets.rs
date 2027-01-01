use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

use crate::common::{core_fixture, iqleb, run_on, run_on_two, stderr_of, stdout_of};

const TARGETS: [&str; 6] = ["csv", "jsonl", "parquet", "arrow", "xlsx", "ods"];

fn plain_xls() -> std::path::PathBuf {
    core_fixture("xls/plain.xls")
}

fn convert_verified(to: &str, output: &Path) -> std::process::Output {
    let child = iqleb()
        .args(["convert", "--verify", "--overwrite", "--to", to, "-o"])
        .arg(output)
        .arg(plain_xls())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn iqleb");
    let pid = child.id();
    let (done, finished) = mpsc::channel();
    let watchdog = std::thread::spawn(move || {
        if finished.recv_timeout(Duration::from_secs(60)).is_err() {
            let _ = Command::new("kill").args(["-9", &pid.to_string()]).status();
            return true;
        }
        false
    });
    let result = child.wait_with_output().expect("wait for iqleb");
    let _ = done.send(());
    assert!(!watchdog.join().unwrap(), "{to}: --verify hung");
    result
}

#[test]
fn verify_of_an_xls_source_finishes_for_every_target() {
    let dir = tempfile::tempdir().unwrap();
    for to in TARGETS {
        let output = dir.path().join(format!("out.{to}"));
        let result = convert_verified(to, &output);
        assert!(result.status.success(), "{to}: {}", stderr_of(&result));
        assert!(stdout_of(&result).contains("✓ verified"), "{to}");
        assert!(output.is_file(), "{to}");
    }
}

#[test]
fn verify_of_an_xls_source_to_ods_matches_the_unverified_output() {
    let dir = tempfile::tempdir().unwrap();
    let verified = dir.path().join("verified.ods");
    let plain = dir.path().join("plain.ods");
    assert!(convert_verified("ods", &verified).status.success());
    let unverified = run_on_two(
        &["convert", "--overwrite", "--to", "ods", "-o"],
        &plain,
        plain_xls(),
    );
    assert!(unverified.status.success());
    let rows = |path: &Path| {
        let out = run_on(&["convert", "--to", "csv", "-o", "-"], path);
        stdout_of(&out)
    };
    assert_eq!(rows(&verified), rows(&plain));
}

#[test]
fn verify_of_an_ods_source_finishes_for_every_other_target() {
    let dir = tempfile::tempdir().unwrap();
    let first = dir.path().join("first.ods");
    assert!(convert_verified("ods", &first).status.success());
    for to in ["csv", "xlsx"] {
        let result = run_on_two(
            &["convert", "--verify", "--overwrite", "--to", to, "-o"],
            dir.path().join(format!("second.{to}")),
            &first,
        );
        assert!(result.status.success(), "{to}: {}", stderr_of(&result));
    }
}
