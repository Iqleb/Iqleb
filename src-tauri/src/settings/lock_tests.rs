use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use std::time::Duration;

use super::*;
use crate::test_exec::LockedSpawn;

const CHILD_DIR: &str = "IQLEB_SETTINGS_CHILD_DIR";
const CHILD_ROLE: &str = "IQLEB_SETTINGS_CHILD_ROLE";
const ROUNDS: u32 = 300;

struct KillOnDrop(Child);

impl Drop for KillOnDrop {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn spawn_child(test: &str, dir: &Path, role: &str) -> Child {
    Command::new(std::env::current_exe().unwrap())
        .args(["--exact", test, "--nocapture", "--test-threads=1"])
        .env(CHILD_DIR, dir)
        .env(CHILD_ROLE, role)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .locked_spawn()
        .unwrap()
}

fn child_context() -> Option<(PathBuf, String)> {
    let dir = std::env::var_os(CHILD_DIR)?;
    let role = std::env::var(CHILD_ROLE).ok()?;
    Some((PathBuf::from(dir).join("settings.json"), role))
}

#[test]
fn child_updates_its_own_key() {
    let Some((path, key)) = child_context() else {
        return;
    };
    for round in 0..ROUNDS {
        let patch = serde_json::json!({ key.as_str(): round });
        super::tests::until_unlocked(|| update_settings_file(&path, patch.clone()));
    }
}

#[test]
fn child_holds_the_lock_until_killed() {
    let Some((path, _)) = child_context() else {
        return;
    };
    let _held = lock_settings(&path, Duration::from_secs(10)).unwrap();
    println!("LOCKED");
    std::thread::sleep(Duration::from_secs(120));
}

#[test]
fn two_processes_keep_both_keys_at_the_last_value() {
    for run in 0..20 {
        let dir = tempfile::tempdir().unwrap();
        let children = ["keyA", "keyB"].map(|key| {
            spawn_child(
                "settings::lock_tests::child_updates_its_own_key",
                dir.path(),
                key,
            )
        });
        for child in children {
            let output = child.wait_with_output().unwrap();
            assert!(
                output.status.success(),
                "run {run}: {}",
                String::from_utf8_lossy(&output.stderr)
            );
        }
        let settings = read_settings_file(&dir.path().join("settings.json"));
        assert_eq!(
            settings.get("keyA"),
            Some(&Value::from(ROUNDS - 1)),
            "run {run}"
        );
        assert_eq!(
            settings.get("keyB"),
            Some(&Value::from(ROUNDS - 1)),
            "run {run}"
        );
    }
}

#[test]
fn a_held_lock_times_out_with_an_error_and_frees_on_drop() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.json");
    let held = lock_settings(&path, Duration::from_secs(1)).unwrap();

    assert!(lock_settings(&path, Duration::from_millis(150)).is_err());

    drop(held);
    assert!(lock_settings(&path, Duration::from_millis(150)).is_ok());
}

#[test]
fn a_lock_held_by_a_killed_process_does_not_block_a_later_save() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.json");
    let mut child = KillOnDrop(spawn_child(
        "settings::lock_tests::child_holds_the_lock_until_killed",
        dir.path(),
        "hold",
    ));
    let mut lines = BufReader::new(child.0.stdout.take().unwrap()).lines();
    assert!(lines.any(|line| line.is_ok_and(|line| line.ends_with("LOCKED"))));
    assert!(lock_settings(&path, Duration::from_millis(100)).is_err());

    child.0.kill().unwrap();
    child.0.wait().unwrap();

    update_settings_file(&path, serde_json::json!({ "language": "ar" })).unwrap();
    assert_eq!(
        read_settings_file(&path).get("language"),
        Some(&Value::from("ar"))
    );
}

#[test]
fn a_leftover_lock_file_does_not_block_a_save() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.json");
    std::fs::write(dir.path().join("settings.json.lock"), b"4194304").unwrap();

    update_settings_file(&path, serde_json::json!({ "language": "ar" })).unwrap();

    assert_eq!(
        read_settings_file(&path).get("language"),
        Some(&Value::from("ar"))
    );
}

#[test]
fn a_waiting_update_gets_the_lock_before_the_holders_next_update() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.json");
    for round in 0..20 {
        let order = Mutex::new(Vec::new());
        let held = lock_settings(&path, LOCK_WAIT).unwrap();
        std::thread::scope(|scope| {
            scope.spawn(|| {
                let _guard = lock_settings(&path, LOCK_WAIT).unwrap();
                order.lock().unwrap().push("waiter");
            });
            let joined = (0..10_000).any(|_| {
                let queued = lock_queues().get(&path).map_or(0, VecDeque::len);
                if queued != 2 {
                    std::thread::sleep(Duration::from_millis(1));
                }
                queued == 2
            });
            assert!(joined, "round {round}: the waiter never joined the queue");
            drop(held);
            let _again = lock_settings(&path, LOCK_WAIT).unwrap();
            order.lock().unwrap().push("holder");
        });
        assert_eq!(
            *order.lock().unwrap(),
            ["waiter", "holder"],
            "round {round}"
        );
    }
}
