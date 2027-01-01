#[cfg(windows)]
use std::fs::File;
use std::path::{Path, PathBuf};

use crate::detail::Detail;
use crate::IqlebError;

#[derive(PartialEq)]
pub(crate) struct FileStamp {
    pub(super) len: u64,
    pub(super) modified: Option<std::time::SystemTime>,
    #[cfg(any(unix, windows))]
    identity: (u64, u64),
}

#[cfg(test)]
thread_local! {
    pub(crate) static AFTER_STAMP: std::cell::RefCell<Option<Box<dyn FnOnce()>>> =
        const { std::cell::RefCell::new(None) };
    pub(crate) static AFTER_FIRST_PASS: std::cell::RefCell<Option<Box<dyn FnOnce()>>> =
        const { std::cell::RefCell::new(None) };
}

#[cfg(test)]
pub(crate) fn after_first_pass() {
    if let Some(hook) = AFTER_FIRST_PASS.with(|hook| hook.borrow_mut().take()) {
        hook();
    }
}

pub(crate) fn stamp(path: &Path) -> Result<FileStamp, IqlebError> {
    let stamp = FileStamp::of(path).map_err(|e| IqlebError::io(path, e))?;
    #[cfg(test)]
    if let Some(hook) = AFTER_STAMP.with(|hook| hook.borrow_mut().take()) {
        hook();
    }
    Ok(stamp)
}

impl FileStamp {
    #[cfg(not(windows))]
    pub(super) fn of(path: &Path) -> std::io::Result<Self> {
        let metadata = std::fs::metadata(path)?;
        Ok(Self {
            len: metadata.len(),
            modified: metadata.modified().ok(),
            #[cfg(unix)]
            identity: {
                use std::os::unix::fs::MetadataExt;
                (metadata.dev(), metadata.ino())
            },
        })
    }

    #[cfg(windows)]
    pub(super) fn of(path: &Path) -> std::io::Result<Self> {
        let file = File::open(path)?;
        let metadata = file.metadata()?;
        let info = winapi_util::file::information(&file)?;
        Ok(Self {
            len: metadata.len(),
            modified: metadata.modified().ok(),
            identity: (info.volume_serial_number(), info.file_index()),
        })
    }
}

pub(crate) fn ensure_unchanged(path: &Path, stamp: &FileStamp) -> Result<(), IqlebError> {
    if FileStamp::of(path).map_err(|e| IqlebError::io(path, e))? == *stamp {
        Ok(())
    } else {
        Err(changed_while_reading(path))
    }
}

pub(crate) fn changed_or(path: &Path, stamp: &FileStamp, error: IqlebError) -> IqlebError {
    ensure_unchanged(path, stamp).err().unwrap_or(error)
}

pub(crate) fn guard_until_end(
    path: PathBuf,
    stamp: FileStamp,
    mut batches: Box<
        dyn Iterator<Item = Result<arrow::record_batch::RecordBatch, IqlebError>> + Send,
    >,
) -> Box<dyn Iterator<Item = Result<arrow::record_batch::RecordBatch, IqlebError>> + Send> {
    let mut stamp = Some(stamp);
    Box::new(std::iter::from_fn(move || {
        let held = stamp.as_ref()?;
        match batches.next() {
            Some(Err(error)) => Some(Err(changed_or(&path, held, error))),
            Some(batch) => Some(batch),
            None => {
                let refusal = ensure_unchanged(&path, held).err().map(Err);
                stamp = None;
                refusal
            }
        }
    }))
}

pub(crate) fn changed_while_reading(path: &Path) -> IqlebError {
    IqlebError::read_detail(
        path,
        Detail::read_interrupted("the file changed while it was being read"),
    )
}
