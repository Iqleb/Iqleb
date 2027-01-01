use std::os::unix::fs::PermissionsExt;
#[cfg(target_os = "linux")]
use std::sync::atomic::{AtomicBool, Ordering};
#[cfg(target_os = "linux")]
use std::sync::Arc;
#[cfg(target_os = "linux")]
use std::time::Duration;

use super::exec_ready::*;

#[cfg(target_os = "macos")]
#[test]
fn runs_at_once_while_the_write_fd_is_still_open() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("tool");
    let held = std::fs::File::create(&path).unwrap();
    std::fs::write(&path, "#!/bin/sh\nexit 0\n").unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    assert!(std::process::Command::new(&path)
        .status()
        .unwrap()
        .success());
    drop(held);
}

#[cfg(target_os = "linux")]
#[test]
fn waits_while_another_thread_holds_the_write_fd_open() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("tool");
    let held = std::fs::File::create(&path).unwrap();
    std::fs::write(&path, "#!/bin/sh\nexit 0\n").unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    let released = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&released);
    let holder = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(200));
        flag.store(true, Ordering::SeqCst);
        drop(held);
    });
    wait_until_executable(&path);
    assert!(released.load(Ordering::SeqCst));
    holder.join().unwrap();
}

#[test]
fn write_executable_returns_a_script_that_runs() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("tool");
    write_executable(&path, "#!/bin/sh\necho hi\n");
    let output = std::process::Command::new(&path).output().unwrap();
    assert_eq!(output.stdout, b"hi\n");
}
