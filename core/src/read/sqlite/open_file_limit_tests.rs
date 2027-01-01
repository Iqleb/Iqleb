use super::*;
use std::process::Command;

const CHILD: &str = "IQLEB_SQLITE_FD_CHILD";

fn cannot_open() -> rusqlite::Error {
    rusqlite::Error::SqliteFailure(
        rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_CANTOPEN),
        Some("unable to open database file".into()),
    )
}

fn in_descriptor_limited_child() -> bool {
    if std::env::var(CHILD).is_ok() {
        return true;
    }
    let name = std::thread::current().name().unwrap().to_string();
    let output = Command::new("prlimit")
        .args(["--nofile=64", "--"])
        .arg(std::env::current_exe().unwrap())
        .args(["--exact", &name, "--include-ignored", "--nocapture"])
        .env(CHILD, "1")
        .stdin(std::process::Stdio::null())
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    false
}

fn exhaust_descriptors() -> Vec<std::fs::File> {
    let mut held = Vec::new();
    while let Ok(file) = std::fs::File::open("/dev/null") {
        held.push(file);
    }
    held
}

#[test]
fn a_cannot_open_out_of_descriptors_is_the_input_open_file_limit_error() {
    if !in_descriptor_limited_child() {
        return;
    }
    let held = exhaust_descriptors();
    let error = read_error(Path::new("s3.db"), cannot_open());
    drop(held);
    assert_eq!(error.kind(), "io");
    let text = error.to_string();
    assert!(text.starts_with("Could not read 's3.db': Too many open files"));
    assert!(text.contains("`ulimit -n`"));
    assert!(error
        .fields()
        .contains(&("detailTag", "input-open-file-limit".to_string())));
}

#[test]
fn a_cannot_open_with_descriptors_to_spare_keeps_the_library_wording() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.db");
    std::fs::write(&path, b"x").unwrap();
    let error = read_error(&path, cannot_open());
    assert!(error.to_string().contains("unable to open database file"));
}

#[test]
fn another_failure_out_of_descriptors_keeps_the_library_wording() {
    if !in_descriptor_limited_child() {
        return;
    }
    let held = exhaust_descriptors();
    let error = read_error(
        Path::new("s3.db"),
        rusqlite::Error::SqliteFailure(
            rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_CORRUPT),
            Some("database disk image is malformed".into()),
        ),
    );
    drop(held);
    assert_ne!(error.kind(), "io");
}

#[test]
fn both_descriptor_exhaustion_codes_map_to_the_input_open_file_limit_error() {
    for code in [23, 24] {
        let error =
            descriptor_io(Path::new("s3.db"), std::io::Error::from_raw_os_error(code)).unwrap();
        assert_eq!(error.kind(), "io");
    }
    assert!(descriptor_io(Path::new("s3.db"), std::io::Error::from_raw_os_error(13)).is_none());
}
