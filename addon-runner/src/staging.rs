use std::io::{Error, ErrorKind, Result};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use tempfile::TempDir;

static LIVE: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());
const REMOVAL_ATTEMPTS: u32 = 20;
const REMOVAL_PAUSE: Duration = Duration::from_millis(25);
const PENDING_DELETE_ATTEMPTS: u32 = 20;
const PENDING_DELETE_PAUSE: Duration = Duration::from_millis(5);

fn live() -> MutexGuard<'static, Vec<PathBuf>> {
    LIVE.lock().unwrap_or_else(PoisonError::into_inner)
}

pub struct LiveFolder(PathBuf);

impl LiveFolder {
    pub fn new(path: &Path) -> Self {
        live().push(path.to_path_buf());
        LiveFolder(path.to_path_buf())
    }
}

impl Drop for LiveFolder {
    fn drop(&mut self) {
        live().retain(|path| *path != self.0);
    }
}

pub fn remove_live_folders() {
    for path in live().iter() {
        for _ in 0..REMOVAL_ATTEMPTS {
            open_up(path);
            match std::fs::remove_dir_all(path) {
                Err(error) if error.kind() != ErrorKind::NotFound => {
                    std::thread::sleep(REMOVAL_PAUSE);
                }
                _ => break,
            }
        }
    }
}

fn open_up(folder: &Path) {
    #[cfg(unix)]
    let _ = std::fs::set_permissions(folder, std::os::unix::fs::PermissionsExt::from_mode(0o700));
    #[cfg(not(unix))]
    let _ = folder;
}

pub struct Staging {
    folder: TempDir,
    output: PathBuf,
    _live: LiveFolder,
}

impl Staging {
    pub(crate) fn create(parent: &Path, name: &str) -> Result<Self> {
        let mut folder = tempfile::Builder::new();
        folder.prefix(".iqleb-addon-");
        #[cfg(unix)]
        folder.permissions(std::os::unix::fs::PermissionsExt::from_mode(0o700));
        let folder = folder.tempdir_in(parent)?;
        let output = folder.path().join(name);
        let _live = LiveFolder::new(folder.path());
        Ok(Staging {
            folder,
            output,
            _live,
        })
    }

    pub fn path(&self) -> &Path {
        self.folder.path()
    }

    pub fn output(&self) -> &Path {
        &self.output
    }

    pub(crate) fn has_output(&self) -> bool {
        std::fs::symlink_metadata(&self.output)
            .is_ok_and(|found| found.is_file() && has_one_name(&found))
    }

    pub(crate) fn used(&self, max_files: usize) -> Result<u64> {
        let mut bytes = 0u64;
        let mut attempts = PENDING_DELETE_ATTEMPTS;
        for (index, entry) in std::fs::read_dir(self.folder.path())?.enumerate() {
            if index == max_files {
                return Err(Error::other("it created too many files"));
            }
            let found = match metadata_after_pending_delete(&entry?.path(), &mut attempts) {
                Err(error) if error.kind() == ErrorKind::NotFound => continue,
                found => found?,
            };
            if !found.is_file() {
                return Err(Error::other("it created something other than a file"));
            }
            bytes = bytes.saturating_add(allocated(&found).max(found.len()));
        }
        Ok(bytes)
    }
}

fn metadata_after_pending_delete(path: &Path, attempts: &mut u32) -> Result<std::fs::Metadata> {
    loop {
        match std::fs::symlink_metadata(path) {
            Err(error)
                if cfg!(windows)
                    && error.kind() == ErrorKind::PermissionDenied
                    && *attempts > 0 =>
            {
                *attempts -= 1;
                std::thread::sleep(PENDING_DELETE_PAUSE);
            }
            found => return found,
        }
    }
}

#[cfg(unix)]
fn allocated(found: &std::fs::Metadata) -> u64 {
    std::os::unix::fs::MetadataExt::blocks(found) * 512
}

#[cfg(not(unix))]
fn allocated(_: &std::fs::Metadata) -> u64 {
    0
}

impl Drop for Staging {
    fn drop(&mut self) {
        open_up(self.folder.path());
    }
}

#[cfg(unix)]
fn has_one_name(found: &std::fs::Metadata) -> bool {
    std::os::unix::fs::MetadataExt::nlink(found) == 1
}

#[cfg(not(unix))]
fn has_one_name(_: &std::fs::Metadata) -> bool {
    true
}
