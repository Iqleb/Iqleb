use std::fs::File;
#[cfg(unix)]
use std::fs::OpenOptions;
use std::path::Path;
#[cfg(unix)]
use std::path::PathBuf;
#[cfg(unix)]
use std::sync::{Mutex, PoisonError};

#[cfg(unix)]
use super::registry::live;

#[cfg(unix)]
pub(super) fn keep_permissions(staged: &File, staged_path: &Path, destination: &Path) {
    use std::os::unix::fs::PermissionsExt;
    let mode = match std::fs::symlink_metadata(destination) {
        Ok(existing) if existing.is_file() => Some(existing.permissions().mode() & 0o777),
        _ => default_mode(staged_path),
    };
    if let Some(mode) = mode {
        let _ = staged.set_permissions(std::fs::Permissions::from_mode(mode));
    }
}

#[cfg(unix)]
pub(super) const CACHED_FOLDERS: usize = 1024;

#[cfg(unix)]
pub(super) type CreationModes = Mutex<std::collections::BTreeMap<PathBuf, u32>>;

#[cfg(unix)]
static CREATION_MODES: CreationModes = Mutex::new(std::collections::BTreeMap::new());

#[cfg(unix)]
pub(super) fn default_mode(staged_path: &Path) -> Option<u32> {
    creation_mode(&CREATION_MODES, staged_path.parent()?, || {
        probe_mode(staged_path)
    })
}

#[cfg(unix)]
pub(super) fn creation_mode(
    cache: &CreationModes,
    folder: &Path,
    probe: impl FnOnce() -> Option<u32>,
) -> Option<u32> {
    let known = cache
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .get(folder)
        .copied();
    if known.is_some() {
        return known;
    }
    let mode = probe()?;
    let mut modes = cache.lock().unwrap_or_else(PoisonError::into_inner);
    if modes.len() >= CACHED_FOLDERS {
        modes.clear();
    }
    modes.insert(folder.to_path_buf(), mode);
    Some(mode)
}

#[cfg(unix)]
pub(super) fn probe_mode(staged_path: &Path) -> Option<u32> {
    use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
    let name = staged_path.file_name()?.to_str()?;
    let stem = name.strip_suffix(".iqleb-tmp").unwrap_or(name);
    let probe = staged_path.with_file_name(format!("{stem}f.iqleb-tmp"));
    {
        let mut registry = live();
        if registry.closed {
            return None;
        }
        registry.probes += 1;
    }
    let mode = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o666)
        .open(&probe)
        .ok()
        .and_then(|file| file.metadata().ok())
        .map(|meta| meta.permissions().mode() & 0o777);
    let _ = std::fs::remove_file(&probe);
    live().probes -= 1;
    mode
}

#[cfg(not(unix))]
pub(super) fn keep_permissions(_staged: &File, _staged_path: &Path, _destination: &Path) {}
