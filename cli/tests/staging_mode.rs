#![cfg(unix)]

use crate::common::iqleb;
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

fn under_umask(umask: u32) -> Command {
    let mut command = Command::new("sh");
    command
        .arg("-c")
        .arg(format!("umask {umask:03o}; exec \"$0\" \"$@\""))
        .arg(iqleb().get_program());
    command
}

pub(crate) fn mode_of(path: &Path) -> u32 {
    std::fs::metadata(path).unwrap().permissions().mode() & 0o777
}

#[test]
fn staged_standard_input_is_owner_only_while_it_is_being_read() {
    let dir = tempfile::tempdir().unwrap();
    let mut child = under_umask(0o022)
        .args(["convert", "-", "--from", "csv", "--to", "json", "-o", "-"])
        .env("TMPDIR", dir.path())
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    stdin.write_all(b"a,b\n1,2\n").unwrap();
    stdin.flush().unwrap();
    let deadline = Instant::now() + Duration::from_secs(30);
    let staged = loop {
        let found = std::fs::read_dir(dir.path())
            .unwrap()
            .flatten()
            .find(|entry| entry.metadata().is_ok_and(|meta| meta.len() > 0));
        match found {
            Some(entry) => break entry.path(),
            None if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(10)),
            None => panic!("standard input was never staged"),
        }
    };
    let observed = mode_of(&staged);
    assert!(std::fs::File::open(&staged).unwrap().try_lock().is_ok());
    drop(stdin);
    assert!(child.wait().unwrap().success());
    assert_eq!(observed, 0o600);
}

#[test]
fn final_modes_follow_the_umask_and_an_overwrite_keeps_the_destination_bits() {
    for umask in [0o000, 0o022, 0o027, 0o077] {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("data.csv");
        std::fs::write(&input, "a,b\n1,2\n").unwrap();
        let fresh = dir.path().join("fresh.jsonl");
        let status = under_umask(umask)
            .arg("convert")
            .arg(&input)
            .arg("-o")
            .arg(&fresh)
            .stdin(Stdio::null())
            .status()
            .unwrap();
        assert!(status.success());
        assert_eq!(mode_of(&fresh), 0o666 & !umask, "umask {umask:03o}");
        for mode in [0o600, 0o644, 0o664, 0o444] {
            let kept = dir.path().join(format!("kept{mode:o}.jsonl"));
            std::fs::write(&kept, "old").unwrap();
            std::fs::set_permissions(&kept, std::fs::Permissions::from_mode(mode)).unwrap();
            let status = under_umask(umask)
                .arg("convert")
                .arg(&input)
                .arg("-o")
                .arg(&kept)
                .arg("--overwrite")
                .stdin(Stdio::null())
                .status()
                .unwrap();
            assert!(status.success());
            assert_eq!(mode_of(&kept), mode, "umask {umask:03o} over {mode:o}");
        }
    }
}
