use std::fs::{File, OpenOptions};
use std::path::Path;

#[cfg(unix)]
pub(crate) fn owner_only() -> OpenOptions {
    use std::os::unix::fs::OpenOptionsExt;
    let mut options = OpenOptions::new();
    options.write(true).create_new(true).mode(0o600);
    options
}

#[cfg(not(unix))]
pub(crate) fn owner_only() -> OpenOptions {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    options
}

#[cfg(windows)]
pub(super) fn create_claimed(path: &Path) -> std::io::Result<File> {
    use std::os::windows::fs::OpenOptionsExt;
    const SHARE_READ_AND_WRITE_BUT_NOT_DELETE: u32 = 0x1 | 0x2;
    OpenOptions::new()
        .write(true)
        .create_new(true)
        .share_mode(SHARE_READ_AND_WRITE_BUT_NOT_DELETE)
        .open(path)
}

#[cfg(windows)]
fn remove_unheld(path: &Path) {
    let _ = std::fs::remove_file(path);
}

const SWEEP_GRACE: std::time::Duration = std::time::Duration::from_secs(5);

pub fn remove_if_abandoned(path: &Path) {
    let recent = std::fs::symlink_metadata(path)
        .and_then(|metadata| metadata.modified())
        .is_ok_and(|modified| {
            let apart = std::time::SystemTime::now()
                .duration_since(modified)
                .unwrap_or_else(|ahead| ahead.duration());
            apart < SWEEP_GRACE
        });
    if !recent && !super::registry::owns(path) {
        remove_unheld(path);
    }
}

#[cfg(unix)]
pub(super) fn create_claimed(path: &Path) -> std::io::Result<File> {
    let file = create_owner_only(path)?;
    match file.try_lock() {
        Err(std::fs::TryLockError::WouldBlock) => Err(std::io::ErrorKind::AlreadyExists.into()),
        _ if !same_file(&file, path) => Err(std::io::ErrorKind::AlreadyExists.into()),
        _ => Ok(file),
    }
}

#[cfg(unix)]
pub(crate) fn create_owner_only(path: &Path) -> std::io::Result<File> {
    use std::os::unix::fs::PermissionsExt;
    let file = owner_only().open(path)?;
    let _ = file.set_permissions(std::fs::Permissions::from_mode(0o600));
    Ok(file)
}

#[cfg(not(unix))]
pub(crate) fn create_owner_only(path: &Path) -> std::io::Result<File> {
    owner_only().open(path)
}

#[cfg(unix)]
fn remove_unheld(path: &Path) {
    if let Ok(file) = File::open(path) {
        if file.try_lock().is_ok() && same_file(&file, path) {
            let _ = std::fs::remove_file(path);
        }
    }
}

#[cfg(unix)]
fn same_file(file: &File, path: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    match (file.metadata(), std::fs::symlink_metadata(path)) {
        (Ok(open), Ok(named)) => open.dev() == named.dev() && open.ino() == named.ino(),
        _ => false,
    }
}
