use super::{
    creation_mode, default_mode, probe_mode, sweep, CreationModes, Registry, CACHED_FOLDERS,
    PROBE_SWEEP_WAIT,
};
use std::cell::Cell;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::Duration;

fn unique(tag: &str) -> std::path::PathBuf {
    Path::new("/probe-tests-absent").join(tag)
}

fn names(dir: &Path) -> Vec<String> {
    std::fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect()
}

#[test]
fn fifty_outputs_in_one_folder_probe_once() {
    let cache = CreationModes::default();
    let folder = unique("one");
    let probes = Cell::new(0);
    for _ in 0..50 {
        let mode = creation_mode(&cache, &folder, || {
            probes.set(probes.get() + 1);
            Some(0o644)
        });
        assert_eq!(mode, Some(0o644));
    }
    assert_eq!(probes.get(), 1);
}

#[test]
fn each_folder_keeps_its_own_mode() {
    let cache = CreationModes::default();
    let (first, second) = (unique("first"), unique("second"));
    assert_eq!(creation_mode(&cache, &first, || Some(0o600)), Some(0o600));
    assert_eq!(creation_mode(&cache, &second, || Some(0o664)), Some(0o664));
    assert_eq!(creation_mode(&cache, &first, || Some(0o777)), Some(0o600));
    assert_eq!(creation_mode(&cache, &second, || Some(0o777)), Some(0o664));
}

#[test]
fn a_failed_probe_is_not_remembered() {
    let cache = CreationModes::default();
    let folder = unique("failed");
    assert_eq!(creation_mode(&cache, &folder, || None), None);
    assert_eq!(creation_mode(&cache, &folder, || Some(0o640)), Some(0o640));
}

#[test]
fn the_probe_runs_without_the_cache_lock() {
    let cache = CreationModes::default();
    let folder = unique("unlocked");
    let mode = creation_mode(&cache, &folder, || {
        assert!(cache.try_lock().is_ok());
        Some(0o644)
    });
    assert_eq!(mode, Some(0o644));
}

#[test]
fn the_cache_stays_bounded() {
    let cache = CreationModes::default();
    for index in 0..CACHED_FOLDERS * 2 + 1 {
        creation_mode(&cache, &unique(&format!("bound{index}")), || Some(0o644));
        assert!(cache.lock().unwrap().len() <= CACHED_FOLDERS);
    }
}

#[test]
fn the_real_probe_matches_a_new_file_and_leaves_nothing_behind() {
    let dir = tempfile::tempdir().unwrap();
    let plain = dir.path().join("plain");
    std::fs::File::create(&plain).unwrap();
    let expected = std::fs::metadata(&plain).unwrap().permissions().mode() & 0o777;
    std::fs::remove_file(&plain).unwrap();
    for index in 0..50 {
        let staged = dir.path().join(format!(".out{index}.iqleb-tmp"));
        assert_eq!(default_mode(&staged), Some(expected));
    }
    assert_eq!(names(dir.path()), Vec::<String>::new());
}

fn registry_with_one_probe(path: &Path) -> Mutex<Registry> {
    Mutex::new(Registry {
        closed: false,
        probes: 1,
        paths: vec![path.to_path_buf()],
    })
}

#[test]
fn a_sweep_waits_for_the_probe_in_flight_and_removes_what_is_registered() {
    let dir = tempfile::tempdir().unwrap();
    let held = dir.path().join("held");
    std::fs::write(&held, b"x").unwrap();
    let registry = registry_with_one_probe(&held);
    let finished = AtomicBool::new(false);
    std::thread::scope(|scope| {
        scope.spawn(|| {
            std::thread::sleep(Duration::from_millis(100));
            finished.store(true, Ordering::SeqCst);
            registry.lock().unwrap().probes -= 1;
        });
        sweep(&registry, Duration::from_secs(30));
        assert!(finished.load(Ordering::SeqCst));
    });
    assert!(registry.lock().unwrap().closed);
    assert!(!held.exists());
}

#[test]
fn a_sweep_stops_waiting_for_a_probe_that_never_finishes() {
    let dir = tempfile::tempdir().unwrap();
    let registry = registry_with_one_probe(&dir.path().join("absent"));
    sweep(&registry, Duration::from_millis(20));
    assert_eq!(registry.lock().unwrap().probes, 1);
}

#[test]
fn the_interrupt_sweep_is_patient_with_a_probe_in_flight() {
    assert!(PROBE_SWEEP_WAIT >= Duration::from_secs(1));
}

#[test]
fn the_cache_has_one_key_per_folder_and_it_is_the_folder() {
    let (first, second) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let cache = CreationModes::default();
    let stage = |path: std::path::PathBuf| {
        creation_mode(&cache, path.parent().unwrap(), || probe_mode(&path)).unwrap()
    };
    for index in 0..5 {
        stage(first.path().join(format!(".a{index}.iqleb-tmp")));
    }
    stage(second.path().join(".b.iqleb-tmp"));
    let modes = cache.lock().unwrap();
    for folder in [first.path(), second.path()] {
        let keys: Vec<_> = modes.keys().filter(|key| key.starts_with(folder)).collect();
        assert_eq!(keys, [&folder.to_path_buf()]);
    }
}
