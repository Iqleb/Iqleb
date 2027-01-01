use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

pub(super) struct Registry {
    pub(super) closed: bool,
    pub(super) probes: usize,
    pub(super) paths: Vec<PathBuf>,
    #[cfg(windows)]
    pub(super) held: std::collections::BTreeMap<PathBuf, File>,
}

static LIVE: Mutex<Registry> = Mutex::new(Registry {
    closed: false,
    probes: 0,
    paths: Vec::new(),
    #[cfg(windows)]
    held: std::collections::BTreeMap::new(),
});

pub(super) fn live() -> MutexGuard<'static, Registry> {
    LIVE.lock().unwrap_or_else(PoisonError::into_inner)
}

pub(super) fn owns(path: &Path) -> bool {
    let folder = |path: &Path| {
        path.parent()
            .and_then(|dir| std::fs::canonicalize(dir).ok())
    };
    let named: Vec<PathBuf> = live()
        .paths
        .iter()
        .filter(|claimed| claimed.file_name() == path.file_name())
        .cloned()
        .collect();
    named.iter().any(|claimed| folder(claimed) == folder(path))
}

pub(super) fn interrupted() -> std::io::Error {
    crate::error::in_house_io(std::io::ErrorKind::Other, "the run was interrupted")
}

pub fn remove_live_claims() {
    sweep(&LIVE, PROBE_SWEEP_WAIT);
}

pub(super) fn sweep(registry: &Mutex<Registry>, patience: std::time::Duration) {
    let mut guard = registry.lock().unwrap_or_else(PoisonError::into_inner);
    guard.closed = true;
    for path in std::mem::take(&mut guard.paths) {
        release(&mut guard, &path);
        let _ = std::fs::remove_file(path);
    }
    drop(guard);
    wait_for_probes(registry, patience);
}

fn wait_for_probes(registry: &Mutex<Registry>, patience: std::time::Duration) {
    let deadline = std::time::Instant::now() + patience;
    let in_flight = || {
        registry
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .probes
    };
    while in_flight() > 0 && std::time::Instant::now() < deadline {
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
}

pub(super) const PROBE_SWEEP_WAIT: std::time::Duration = std::time::Duration::from_secs(2);

#[cfg(windows)]
pub(super) fn hold(registry: &mut Registry, path: &Path, handle: File) -> Option<File> {
    registry.held.insert(path.to_path_buf(), handle);
    None
}

#[cfg(windows)]
pub(super) fn release(registry: &mut Registry, path: &Path) {
    registry.held.remove(path);
}

#[cfg(windows)]
pub(super) fn release_to_publish(registry: &mut Registry, path: &Path) {
    if let Some(handle) = registry.held.remove(path) {
        let _ = handle.set_modified(std::time::SystemTime::now());
    }
}

#[cfg(unix)]
pub(super) fn hold(_registry: &mut Registry, _path: &Path, handle: File) -> Option<File> {
    Some(handle)
}

#[cfg(unix)]
pub(super) fn release(_registry: &mut Registry, _path: &Path) {}

#[cfg(unix)]
pub(super) fn release_to_publish(_registry: &mut Registry, _path: &Path) {}
