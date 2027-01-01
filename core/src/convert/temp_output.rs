use std::cell::RefCell;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::claim::ClaimedFile;
use crate::detail::Ours;
use crate::IqlebError;

use super::OnExisting;

thread_local! {
    static REPLACED: RefCell<Option<Vec<PathBuf>>> = const { RefCell::new(None) };
}

pub fn watch_replaced<T>(output: &Path, run: impl FnOnce() -> T) -> (T, bool) {
    REPLACED.set(Some(Vec::new()));
    let result = run();
    let replaced = REPLACED.take().unwrap_or_default();
    let library = output.with_extension("mtl");
    let ours = replaced
        .iter()
        .any(|path| path == output || *path == library);
    (result, ours)
}

fn rename_noting_replaced(claim: ClaimedFile, output: &Path) -> std::io::Result<()> {
    let existed = output.symlink_metadata().is_ok();
    claim.rename(output)?;
    if existed {
        REPLACED.with_borrow_mut(|replaced| {
            if let Some(replaced) = replaced {
                replaced.push(output.to_path_buf());
            }
        });
    }
    Ok(())
}

pub struct TempOutput {
    claim: ClaimedFile,
}

#[cfg(unix)]
pub(super) const STAGING_PATH_LIMIT: usize =
    if cfg!(any(target_os = "linux", target_os = "android")) {
        4095
    } else {
        1023
    };
#[cfg(not(unix))]
pub(super) const STAGING_PATH_LIMIT: usize = usize::MAX;

const SEPARATOR_AND_PROBE_BYTES: usize = 2;

fn staging_folder_bytes(output: &Path) -> usize {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        output
            .parent()
            .map_or(0, |folder| folder.as_os_str().as_bytes().len())
    }
    #[cfg(not(unix))]
    {
        let _ = output;
        0
    }
}

pub(super) fn staging_name(folder_bytes: usize, pid: u32, seq: u64, nanos: u32) -> Option<String> {
    let room = STAGING_PATH_LIMIT.saturating_sub(folder_bytes + SEPARATOR_AND_PROBE_BYTES);
    [
        format!(".{pid:x}-{seq:x}-{nanos:x}.iqleb-tmp"),
        format!(".{seq:x}-0-0.iqleb-tmp"),
    ]
    .into_iter()
    .find(|name| name.len() <= room)
}

impl TempOutput {
    pub fn reserve(output: &Path) -> std::io::Result<TempOutput> {
        static SEQUENCE: AtomicU64 = AtomicU64::new(0);
        let folder_bytes = staging_folder_bytes(output);
        for _ in 0..32 {
            let nanos = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.subsec_nanos())
                .unwrap_or(0);
            let seq = SEQUENCE.fetch_add(1, Ordering::Relaxed);
            let name =
                staging_name(folder_bytes, std::process::id(), seq, nanos).ok_or_else(|| {
                    crate::error::in_house_io(
                        ErrorKind::InvalidFilename,
                        format!(
                            "the output path is {} bytes, too long to stage a temporary file \
                             beside it within the {STAGING_PATH_LIMIT} byte path limit",
                            output.as_os_str().len()
                        ),
                    )
                })?;
            match ClaimedFile::create(&output.with_file_name(name)) {
                Ok(claim) => return Ok(TempOutput { claim }),
                Err(e) if e.kind() == ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e),
            }
        }
        Err(crate::error::in_house_io(
            ErrorKind::Other,
            "could not reserve a unique temporary file",
        ))
    }

    pub fn path(&self) -> &Path {
        self.claim.path()
    }

    pub fn unhold(&self) {
        self.claim.unhold();
    }

    pub fn commit(self, output: &Path) -> Result<(), IqlebError> {
        self.commit_with(output, OnExisting::Replace)
    }

    pub fn commit_with(self, output: &Path, on_existing: OnExisting) -> Result<(), IqlebError> {
        match on_existing {
            OnExisting::Replace => rename_noting_replaced(self.claim, output),
            OnExisting::Preserve => self.claim.link_noreplace(output),
            OnExisting::Refuse => {
                self.claim
                    .link_noreplace(output)
                    .map_err(|error| match error.kind() {
                        ErrorKind::AlreadyExists => ErrorKind::AlreadyExists.into(),
                        _ => error,
                    })
            }
        }
        .map_err(|e| publish_failure(output, on_existing, e))
    }
}

pub(super) fn publish_failure(
    output: &Path,
    on_existing: OnExisting,
    error: std::io::Error,
) -> IqlebError {
    let refused = on_existing == OnExisting::Replace
        && error.kind() == ErrorKind::PermissionDenied
        && output
            .symlink_metadata()
            .is_ok_and(|metadata| metadata.is_file());
    if refused {
        IqlebError::write_ours(
            output,
            Ours::OutputReplaceRefused {
                message: error.to_string(),
            },
        )
    } else {
        IqlebError::write_foreign(output, error)
    }
}
