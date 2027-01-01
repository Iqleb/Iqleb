use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

static RECREATABLE: Mutex<BTreeSet<PathBuf>> = Mutex::new(BTreeSet::new());

fn plain(path: &Path) -> PathBuf {
    path.components()
        .filter(|part| !matches!(part, std::path::Component::CurDir))
        .collect()
}

pub fn recreatable(dir: &Path) -> bool {
    RECREATABLE
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .contains(&plain(dir))
}

pub fn allow_recreate(dir: &Path) {
    RECREATABLE
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .insert(plain(dir));
}

pub(super) fn open_recreating<T>(
    path: &Path,
    mut open: impl FnMut() -> std::io::Result<T>,
) -> std::io::Result<T> {
    let first = match open() {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => error,
        other => return other,
    };
    let Some(parent) = path.parent().filter(|parent| recreatable(parent)) else {
        return Err(first);
    };
    for _ in 1..3 {
        if std::fs::create_dir_all(parent).is_err() {
            break;
        }
        owner_usable(parent);
        match open() {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            other => return other,
        }
    }
    Err(first)
}

pub fn create_dir_usable(path: &Path) -> std::io::Result<()> {
    std::fs::create_dir(path)?;
    owner_usable(path);
    Ok(())
}

#[cfg(unix)]
fn owner_usable(dir: &Path) {
    use std::os::unix::fs::PermissionsExt;
    if let Ok(metadata) = std::fs::metadata(dir) {
        let mode = metadata.permissions().mode() | 0o700;
        let _ = std::fs::set_permissions(dir, std::fs::Permissions::from_mode(mode));
    }
}

#[cfg(not(unix))]
fn owner_usable(_dir: &Path) {}
