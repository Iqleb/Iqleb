use std::path::PathBuf;
use std::time::Duration;

use super::{child::Child, filter, prepare, supported};
use crate::sandbox::{Launch, NotStarted};
use crate::Limits;

#[test]
fn a_kernel_without_the_needed_landlock_version_is_refused_by_name() {
    for version in [-1, 0, 1, 2] {
        let reason = supported(version).unwrap_err();
        assert!(reason.contains("Linux 6.2"), "{reason}");
    }
    assert_eq!(supported(3), Ok(()));
}

fn refusal(change: impl FnOnce(&mut Child, &PathBuf)) -> String {
    let folder = tempfile::tempdir().unwrap();
    let staging = folder.path().join("staging");
    std::fs::create_dir(&staging).unwrap();
    std::fs::write(staging.join("mine"), "x").unwrap();
    let launch = Launch {
        executable: "/bin/true".as_ref(),
        arguments: &[],
        files: &[],
        staging: &staging,
        input: "/bin/true".as_ref(),
        input_by_path: false,
        limits: &Limits::new(Duration::from_secs(5), 1 << 30, 1 << 20),
    };
    match prepare(&launch, |child| change(child, &staging)) {
        Err(NotStarted::Sandbox(reason)) => reason,
        Err(NotStarted::Program(reason)) => panic!("{reason}"),
        Ok(mut started) => {
            started.process.kill();
            "started".to_string()
        }
    }
}

#[test]
fn a_child_that_dies_before_the_program_without_a_report_is_refused_as_unprotected() {
    const RETURN: u16 = 0x06;
    const KILL_PROCESS: u32 = 0x8000_0000;
    if super::files::landlock_version() < 3 {
        return;
    }
    let reason = refusal(|child, _| {
        child.filter.program[0] = libc::sock_filter {
            code: RETURN,
            jt: 0,
            jf: 0,
            k: KILL_PROCESS,
        };
    });
    assert!(reason.contains("ended before the program"), "{reason}");
}

#[test]
fn a_start_with_a_part_of_the_protection_missing_is_refused() {
    use std::os::unix::ffi::OsStrExt;
    if super::files::landlock_version() < 3 {
        return;
    }
    let path = |path: PathBuf| std::ffi::CString::new(path.as_os_str().as_bytes()).unwrap();
    assert_eq!(refusal(|_, _| ()), "started");
    for (step, reason) in [
        (1, refusal(|child, _| child.launcher = 1)),
        (4, refusal(|child, _| child.rules = -1)),
        (
            9,
            refusal(|child, _| child.filter.program[0] = filter::asking()[4]),
        ),
        (
            10,
            refusal(|child, staging| child.decoy = path(staging.join("mine"))),
        ),
        (
            10,
            refusal(|child, staging| child.beside_decoy = path(staging.join("new"))),
        ),
    ] {
        assert!(
            reason.starts_with(&format!("step {step} ")),
            "{step}: {reason}"
        );
    }
}
