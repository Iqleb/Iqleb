#![cfg(unix)]

use std::ffi::OsString;
use std::os::unix::ffi::OsStringExt;
use std::process::{Command, Stdio};

#[test]
fn non_unicode_argument_is_reported_by_name_with_exit_1() {
    let bad = OsString::from_vec(b"b\xff".to_vec());
    let output = Command::new(env!("CARGO_BIN_EXE_xtask"))
        .arg("sha256sums")
        .arg(&bad)
        .stdin(Stdio::null())
        .output()
        .expect("run xtask");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(1), "{stderr}");
    assert!(!stderr.contains("panicked"), "{stderr}");
    assert!(stderr.contains(r"b\xFF"), "{stderr}");
}
