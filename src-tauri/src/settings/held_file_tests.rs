use std::os::windows::fs::OpenOptionsExt;
use std::sync::mpsc;

use super::*;

const NOTHING_SHARED: u32 = 0;
const READ_SHARED: u32 = 1;
const SAVED: &[u8] = b"{\"language\":\"ar\"}";

fn settings_in(dir: &tempfile::TempDir, bytes: &[u8]) -> PathBuf {
    let path = dir.path().join("settings.json");
    std::fs::write(&path, bytes).unwrap();
    path
}

fn hold(path: &Path, share: u32) -> File {
    OpenOptions::new()
        .read(true)
        .share_mode(share)
        .open(path)
        .unwrap()
}

fn while_held<T>(path: &Path, share: u32, act: impl FnOnce() -> T) -> T {
    std::thread::scope(|scope| {
        let (held, ready) = mpsc::channel();
        scope.spawn(move || {
            let _file = hold(path, share);
            held.send(()).unwrap();
            std::thread::sleep(Duration::from_millis(50));
        });
        ready.recv().unwrap();
        act()
    })
}

fn kept_copy(path: &Path) -> PathBuf {
    sibling(path, ".corrupt")
}

#[test]
fn a_save_waits_for_a_program_that_holds_the_file_and_keeps_every_key() {
    for share in [NOTHING_SHARED, READ_SHARED] {
        let dir = tempfile::tempdir().unwrap();
        let path = settings_in(&dir, SAVED);

        while_held(&path, share, || {
            update_settings_file(&path, serde_json::json!({ "target": "csv" })).unwrap();
        });

        let settings = read_settings_file(&path);
        assert_eq!(settings.get("language"), Some(&Value::from("ar")));
        assert_eq!(settings.get("target"), Some(&Value::from("csv")));
        assert!(!kept_copy(&path).exists());
    }
}

#[test]
fn a_load_waits_for_a_program_that_holds_the_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = settings_in(&dir, SAVED);

    let settings = while_held(&path, NOTHING_SHARED, || read_settings_file(&path));

    assert_eq!(settings.get("language"), Some(&Value::from("ar")));
    assert!(!kept_copy(&path).exists());
}

#[test]
fn a_damaged_file_that_is_held_is_kept_aside_once_it_is_free() {
    let dir = tempfile::tempdir().unwrap();
    let path = settings_in(&dir, b"{ damaged");

    while_held(&path, READ_SHARED, || {
        update_settings_file(&path, serde_json::json!({ "target": "csv" })).unwrap();
    });

    assert_eq!(std::fs::read(kept_copy(&path)).unwrap(), b"{ damaged");
    assert_eq!(
        read_settings_file(&path).get("target"),
        Some(&Value::from("csv"))
    );
}

#[test]
fn a_file_that_stays_held_fails_the_save_and_is_left_as_it_was() {
    for share in [NOTHING_SHARED, READ_SHARED] {
        let dir = tempfile::tempdir().unwrap();
        let path = settings_in(&dir, SAVED);
        let held = hold(&path, share);

        let saved = update_settings_file(&path, serde_json::json!({ "target": "csv" }));

        assert!(saved.is_err());
        drop(held);
        assert_eq!(std::fs::read(&path).unwrap(), SAVED);
        assert!(!kept_copy(&path).exists());
    }
}

#[test]
fn a_save_that_waits_for_every_step_stays_within_the_lock_wait() {
    assert!(HELD_WAIT * 3 < LOCK_WAIT);
}

#[test]
fn a_read_that_is_denied_is_not_retried() {
    let dir = tempfile::tempdir().unwrap();
    let calls = std::cell::Cell::new(0);

    let read = retry_while_held(HELD, || {
        calls.set(calls.get() + 1);
        std::fs::read(dir.path())
    });

    assert_eq!(read.unwrap_err().raw_os_error(), Some(5));
    assert_eq!(calls.get(), 1);
}
