use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use super::*;
use crate::test_support::file_names;

const LOCK_TIMEOUT: &str = "settings.json is locked by another Iqleb window";
const WRITE_BUDGET: Duration = Duration::from_secs(120);

fn write_settings_file(path: &Path, settings: &Map<String, Value>) -> Result<(), AppError> {
    let _guard = lock_settings(path, LOCK_WAIT)?;
    write_unlocked(path, settings)
}

pub(super) fn until_unlocked(mut write: impl FnMut() -> Result<(), AppError>) {
    let give_up = Instant::now() + WRITE_BUDGET;
    loop {
        match write() {
            Ok(()) => return,
            Err(err) if err.message == LOCK_TIMEOUT && Instant::now() < give_up => {}
            Err(err) => panic!("{err:?}"),
        }
    }
}

#[test]
fn merge_settings_adds_and_overwrites_only_named_keys() {
    let mut base = Map::new();
    base.insert("target".into(), Value::from("parquet"));
    base.insert("windowWidth".into(), Value::from(760.0));

    let merged = merge_settings(
        base,
        serde_json::json!({ "target": "csv", "language": "ar" }),
    );
    assert_eq!(merged.get("target"), Some(&Value::from("csv")));
    assert_eq!(merged.get("language"), Some(&Value::from("ar")));
    assert_eq!(merged.get("windowWidth"), Some(&Value::from(760.0)));
}

#[test]
fn merge_settings_ignores_a_non_object_patch() {
    let mut base = Map::new();
    base.insert("codec".into(), Value::from("zstd"));
    let merged = merge_settings(base.clone(), serde_json::json!("nonsense"));
    assert_eq!(merged, base);
}

#[test]
fn a_debug_build_keeps_its_own_settings_and_webview_profile() {
    let expected = if cfg!(debug_assertions) {
        "com.iqleb.desktop.dev"
    } else {
        "com.iqleb.desktop"
    };
    assert_eq!(app_context().config().identifier, expected);
}

fn big_map(fill: char) -> Map<String, Value> {
    let mut map = Map::new();
    map.insert("note".into(), Value::from(fill.to_string().repeat(200_000)));
    map
}

struct StopOnDrop<'a>(&'a AtomicBool);

impl Drop for StopOnDrop<'_> {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

#[test]
fn a_failed_write_leaves_no_temp_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.json");
    std::fs::create_dir_all(path.join("keep")).unwrap();

    assert!(write_settings_file(&path, &big_map('a')).is_err());
    assert_eq!(
        file_names(dir.path()),
        ["settings.json", "settings.json.lock"]
    );
}

#[test]
fn concurrent_writers_never_expose_a_torn_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.json");
    write_settings_file(&path, &big_map('z')).unwrap();
    let done = AtomicBool::new(false);
    std::thread::scope(|scope| {
        let _stop_reader = StopOnDrop(&done);
        let writers: Vec<_> = ['a', 'b', 'c']
            .into_iter()
            .map(|fill| {
                let path = &path;
                scope.spawn(move || {
                    for _ in 0..200 {
                        until_unlocked(|| write_settings_file(path, &big_map(fill)));
                    }
                })
            })
            .collect();
        let reader = scope.spawn(|| {
            while !done.load(Ordering::Relaxed) {
                let settings = read_settings_file(&path);
                let note = settings.get("note").and_then(Value::as_str);
                let note = note.expect("settings.json vanished or was torn");
                assert_eq!(note.len(), 200_000);
                assert!(note.bytes().all(|byte| byte == note.as_bytes()[0]));
                std::thread::sleep(Duration::from_millis(1));
            }
        });
        for writer in writers {
            writer.join().unwrap();
        }
        done.store(true, Ordering::Relaxed);
        reader.join().unwrap();
    });
    assert_eq!(
        file_names(dir.path()),
        ["settings.json", "settings.json.lock"]
    );
}

#[test]
fn a_read_waits_for_a_replace_that_is_in_flight() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.json");
    write_settings_file(&path, &big_map('z')).unwrap();
    let in_flight = lock_settings(&path, Duration::from_secs(1)).unwrap();
    std::fs::remove_file(&path).unwrap();
    std::thread::scope(|scope| {
        let reader = scope.spawn(|| read_settings_file(&path));
        std::thread::sleep(Duration::from_millis(200));
        std::fs::write(&path, br#"{"note":"replaced"}"#).unwrap();
        drop(in_flight);
        let settings = reader.join().unwrap();
        assert_eq!(settings.get("note"), Some(&Value::from("replaced")));
    });
}

#[test]
fn concurrent_updates_keep_every_key() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.json");
    std::thread::scope(|scope| {
        for thread in 0..4 {
            let path = &path;
            scope.spawn(move || {
                for round in 0..100 {
                    let patch = serde_json::json!({ format!("key{thread}"): round });
                    until_unlocked(|| update_settings_file(path, patch.clone()));
                }
            });
        }
    });
    let settings = read_settings_file(&path);
    for thread in 0..4 {
        assert_eq!(
            settings.get(&format!("key{thread}")),
            Some(&Value::from(99))
        );
    }
}
