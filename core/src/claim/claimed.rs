use std::fs::File;
use std::path::{Path, PathBuf};

use super::create::{create_claimed, create_owner_only};
use super::held::once_released;
use super::permissions::keep_permissions;
use super::recreate::open_recreating;
use super::registry::{hold, interrupted, live, release, release_to_publish};

#[derive(Debug)]
pub struct ClaimedFile {
    path: PathBuf,
    handle: Option<File>,
    moved: bool,
}

impl ClaimedFile {
    pub fn create(path: &Path) -> std::io::Result<ClaimedFile> {
        let mut registry = live();
        if registry.closed {
            return Err(interrupted());
        }
        let handle = open_recreating(path, || create_claimed(path))?;
        registry.paths.push(path.to_path_buf());
        Ok(ClaimedFile {
            handle: hold(&mut registry, path, handle),
            path: path.to_path_buf(),
            moved: false,
        })
    }

    pub fn reserve(path: &Path) -> std::io::Result<ClaimedFile> {
        if cfg!(windows) {
            return ClaimedFile::create(path);
        }
        let mut registry = live();
        if registry.closed {
            return Err(interrupted());
        }
        open_recreating(path, || create_owner_only(path))?;
        registry.paths.push(path.to_path_buf());
        Ok(ClaimedFile {
            handle: None,
            path: path.to_path_buf(),
            moved: false,
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn unhold(&self) {
        release(&mut live(), &self.path);
    }

    pub fn rename(mut self, to: &Path) -> std::io::Result<()> {
        release_to_publish(&mut live(), &self.path);
        self.publish_mode(to);
        let mut displaced = None;
        once_released(|| publish_over(&self.path, to, &mut displaced))?;
        self.moved = true;
        Ok(())
    }

    pub fn link_noreplace(mut self, to: &Path) -> std::io::Result<()> {
        release_to_publish(&mut live(), &self.path);
        self.publish_mode(to);
        match std::fs::hard_link(&self.path, to) {
            Err(error)
                if error.kind() == std::io::ErrorKind::AlreadyExists
                    || to.symlink_metadata().is_ok() =>
            {
                Err(std::io::ErrorKind::AlreadyExists.into())
            }
            Err(_) => once_released(|| move_noreplace(&self.path, to)).map(|()| self.moved = true),
            Ok(()) => Ok(()),
        }
    }

    fn publish_mode(&self, to: &Path) {
        if let Some(handle) = &self.handle {
            keep_permissions(handle, &self.path, to);
        }
    }
}

impl Drop for ClaimedFile {
    fn drop(&mut self) {
        let mut registry = live();
        if !self.moved {
            release(&mut registry, &self.path);
            if std::fs::remove_file(&self.path).is_err() && cfg!(windows) {
                retry_removal(self.path.clone());
            }
        }
        registry.paths.retain(|path| *path != self.path);
    }
}

const REMOVAL_RETRIES: u32 = 300;
const REMOVAL_RETRY_INTERVAL: std::time::Duration = std::time::Duration::from_millis(100);

pub(super) type FileId = (u64, u64);

#[cfg(any(windows, test))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum BackupState {
    Missing,
    UntouchedPlaceholder,
    DifferentFile,
    Unreadable,
}

#[cfg(any(windows, test))]
const ACCESS_DENIED: i32 = 5;
#[cfg(any(windows, test))]
const BACKUP_RESERVE_ATTEMPTS: usize = 32;

#[cfg(windows)]
fn publish_over(
    from: &Path,
    to: &Path,
    displaced: &mut Option<(PathBuf, FileId)>,
) -> std::io::Result<()> {
    publish_attempt(
        from,
        to,
        displaced,
        replace_existing,
        inspect_backup,
        reserve_backup,
    )
}

#[cfg(not(windows))]
fn publish_over(
    from: &Path,
    to: &Path,
    _displaced: &mut Option<(PathBuf, FileId)>,
) -> std::io::Result<()> {
    std::fs::rename(from, to)
}

#[cfg(any(windows, test))]
pub(super) fn publish_attempt(
    from: &Path,
    to: &Path,
    displaced: &mut Option<(PathBuf, FileId)>,
    replace: impl FnOnce(&Path, &Path, &Path) -> std::io::Result<()>,
    inspect: impl Fn(&Path, FileId) -> BackupState,
    reserve: impl FnOnce(&Path) -> std::io::Result<(PathBuf, FileId)>,
) -> std::io::Result<()> {
    let rename_err = match std::fs::rename(from, to) {
        Ok(()) => {
            if let Some((old, _)) = displaced.take() {
                discard(&old);
            }
            return Ok(());
        }
        Err(error) => error,
    };
    if let Some((old, placeholder_id)) = displaced.take() {
        reconcile_backup(old, placeholder_id, to, displaced, &inspect);
        return Err(rename_err);
    }
    if !can_replace(to, &rename_err) {
        return Err(rename_err);
    }
    let Ok((backup, placeholder_id)) = reserve(from) else {
        return Err(rename_err);
    };
    match replace(from, to, &backup) {
        Ok(()) => {
            discard(&backup);
            Ok(())
        }
        Err(_) => {
            reconcile_backup(backup, placeholder_id, to, displaced, &inspect);
            Err(rename_err)
        }
    }
}

#[cfg(any(windows, test))]
fn can_replace(to: &Path, error: &std::io::Error) -> bool {
    error.raw_os_error() == Some(ACCESS_DENIED)
        && to
            .symlink_metadata()
            .is_ok_and(|metadata| metadata.is_file() && !metadata.permissions().readonly())
}

#[cfg(any(windows, test))]
fn reconcile_backup(
    backup: PathBuf,
    placeholder_id: FileId,
    to: &Path,
    displaced: &mut Option<(PathBuf, FileId)>,
    inspect: impl Fn(&Path, FileId) -> BackupState,
) {
    match inspect(&backup, placeholder_id) {
        BackupState::Missing => {}
        BackupState::UntouchedPlaceholder => discard(&backup),
        BackupState::DifferentFile | BackupState::Unreadable => {
            if move_noreplace(&backup, to).is_err() {
                *displaced = Some((backup, placeholder_id));
            }
        }
    }
}

#[cfg(any(windows, test))]
pub(super) fn reserve_backup(from: &Path) -> std::io::Result<(PathBuf, FileId)> {
    static SEQUENCE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    for _ in 0..BACKUP_RESERVE_ATTEMPTS {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|duration| duration.subsec_nanos())
            .unwrap_or(0);
        let seq = SEQUENCE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let name = format!(".{:x}-{seq:x}-{nanos:x}.iqleb-old", std::process::id());
        let path = from.with_file_name(name);
        match std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create_new(true)
            .open(&path)
        {
            Ok(file) => match file_id(&file) {
                Ok(id) => return Ok((path, id)),
                Err(error) => {
                    drop(file);
                    discard(&path);
                    return Err(error);
                }
            },
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        }
    }
    Err(std::io::Error::new(
        std::io::ErrorKind::AlreadyExists,
        "could not reserve a backup file",
    ))
}

#[cfg(any(windows, test))]
pub(super) fn inspect_backup(path: &Path, placeholder_id: FileId) -> BackupState {
    let file = match File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return BackupState::Missing;
        }
        Err(_) => return BackupState::Unreadable,
    };
    match (file_id(&file), file.metadata()) {
        (Ok(id), Ok(metadata)) if id == placeholder_id && metadata.len() == 0 => {
            BackupState::UntouchedPlaceholder
        }
        (Ok(_), Ok(_)) => BackupState::DifferentFile,
        _ => BackupState::Unreadable,
    }
}

#[cfg(windows)]
fn file_id(file: &File) -> std::io::Result<FileId> {
    let info = winapi_util::file::information(file)?;
    Ok((info.volume_serial_number(), info.file_index()))
}

#[cfg(all(test, not(windows)))]
fn file_id(file: &File) -> std::io::Result<FileId> {
    use std::os::unix::fs::MetadataExt;
    let metadata = file.metadata()?;
    Ok((metadata.dev(), metadata.ino()))
}

#[cfg(any(windows, test))]
fn discard(kept: &Path) {
    match std::fs::remove_file(kept) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
            retry_removal(kept.to_path_buf());
        }
        _ => {}
    }
}

#[cfg(windows)]
#[allow(unsafe_code)]
pub(super) fn replace_existing(from: &Path, to: &Path, kept: &Path) -> std::io::Result<()> {
    use std::os::windows::ffi::OsStrExt;

    #[link(name = "kernel32")]
    extern "system" {
        fn ReplaceFileW(
            replaced: *const u16,
            replacement: *const u16,
            backup: *const u16,
            flags: u32,
            exclude: *mut u8,
            reserved: *mut u8,
        ) -> i32;
    }

    let wide = |path: &Path| -> Vec<u16> { path.as_os_str().encode_wide().chain([0]).collect() };
    let (from, to, kept) = (wide(from), wide(to), wide(kept));
    let replaced = unsafe {
        ReplaceFileW(
            to.as_ptr(),
            from.as_ptr(),
            kept.as_ptr(),
            0,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        )
    };
    match replaced {
        0 => Err(std::io::Error::last_os_error()),
        _ => Ok(()),
    }
}

#[cfg(windows)]
#[allow(unsafe_code)]
pub(super) fn move_noreplace(from: &Path, to: &Path) -> std::io::Result<()> {
    use std::os::windows::ffi::OsStrExt;

    #[link(name = "kernel32")]
    extern "system" {
        fn MoveFileExW(existing: *const u16, new: *const u16, flags: u32) -> i32;
    }

    let wide = |path: &Path| -> Vec<u16> { path.as_os_str().encode_wide().chain([0]).collect() };
    let (from, to) = (wide(from), wide(to));
    match unsafe { MoveFileExW(from.as_ptr(), to.as_ptr(), 0) } {
        0 => Err(std::io::Error::last_os_error()),
        _ => Ok(()),
    }
}

#[cfg(not(windows))]
pub(super) fn move_noreplace(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(to)?;
    std::fs::rename(from, to).inspect_err(|_| {
        let _ = std::fs::remove_file(to);
    })
}

fn retry_removal(path: PathBuf) {
    let _ = std::thread::Builder::new()
        .name("iqleb-staging-cleanup".into())
        .spawn(move || {
            for _ in 0..REMOVAL_RETRIES {
                match std::fs::remove_file(&path) {
                    Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
                        std::thread::sleep(REMOVAL_RETRY_INTERVAL)
                    }
                    _ => return,
                }
            }
        });
}
