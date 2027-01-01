#![cfg(target_os = "linux")]

use std::path::Path;
use std::process::Command;

use iqleb_core::video::Container;

use super::support::*;

const CHILD_ENV: &str = "IQLEB_VIDEO_DISK_FULL_CHILD";
const FILE_LIMIT: u64 = 1 << 20;

#[allow(unsafe_code)]
fn limit_file_size(bytes: u64) {
    #[repr(C)]
    struct Rlimit {
        cur: u64,
        max: u64,
    }
    extern "C" {
        fn setrlimit(resource: u32, rlim: *const Rlimit) -> i32;
        fn signal(signal: i32, handler: usize) -> usize;
    }
    const RLIMIT_FSIZE: u32 = 1;
    const SIGXFSZ: i32 = 25;
    const SIG_IGN: usize = 1;
    let limit = Rlimit {
        cur: bytes,
        max: bytes,
    };
    unsafe {
        signal(SIGXFSZ, SIG_IGN);
        assert_eq!(setrlimit(RLIMIT_FSIZE, &limit), 0);
    }
}

fn in_limited_child(name: &str, input: &Path, check: impl Fn(&Path)) {
    if let Ok(path) = std::env::var(CHILD_ENV) {
        limit_file_size(FILE_LIMIT);
        check(Path::new(&path));
        return;
    }
    let output = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", name, "--include-ignored", "--nocapture"])
        .env(CHILD_ENV, input)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{name} did not finish cleanly ({:?}):\n{}{}",
        output.status,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

fn full_disk_leaves_only_the_input(input: &Path, target: Container) {
    let dir = tempfile::tempdir().unwrap();
    let output = dir.path().join(format!("out.{}", target.name()));
    let result = run_file(
        input,
        &output,
        target,
        &Default::default(),
        &iqleb_core::ConversionCancellation::new(),
        |_| {},
    );
    let error = result.expect_err("the output fitted under the file size limit");
    assert_eq!(error.kind(), "write-failed", "{error}");
    let left: Vec<_> = std::fs::read_dir(dir.path()).unwrap().collect();
    assert!(left.is_empty(), "{left:?}");
}

fn input_of(extension: &str, bytes: &[u8]) -> (tempfile::TempDir, std::path::PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(format!("input.{extension}"));
    std::fs::write(&path, bytes).unwrap();
    (dir, path)
}

#[test]
fn a_full_disk_while_writing_matroska_is_a_clean_write_failure() {
    let (_dir, input) = input_of("mp4", &Mp4::samples(60, 64 << 10).build());
    in_limited_child(
        "video_hostile::disk_full::a_full_disk_while_writing_matroska_is_a_clean_write_failure",
        &input,
        |path| full_disk_leaves_only_the_input(path, Container::Mkv),
    );
}

#[test]
fn a_full_disk_while_writing_mp4_is_a_clean_write_failure() {
    let (_dir, input) = input_of("mp4", &Mp4::samples(60, 64 << 10).build());
    in_limited_child(
        "video_hostile::disk_full::a_full_disk_while_writing_mp4_is_a_clean_write_failure",
        &input,
        |path| full_disk_leaves_only_the_input(path, Container::Mp4),
    );
}
