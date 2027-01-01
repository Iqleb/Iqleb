use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};

use icu_normalizer::DecomposingNormalizerBorrowed;
use thiserror::Error;

use super::rtf::{
    read_with_attachments, RtfImportReport, RtfReadError, MAX_RTF_INPUT_BYTES, MEMORY_STAGE,
};
use crate::read::guard::Budget;
use crate::IqlebError;

pub const MAX_RTFD_ENTRIES: usize = 1_024;
pub const MAX_RTFD_TXT_BYTES: usize = MAX_RTF_INPUT_BYTES;
pub const MAX_RTFD_ATTACHMENT_BYTES: usize = 16 * 1024 * 1024;
pub const MAX_RTFD_TOTAL_BYTES: usize = 64 * 1024 * 1024;

#[derive(Debug, Error)]
pub enum RtfdReadError {
    #[error("RTFD input must be a directory bundle containing TXT.rtf")]
    NotBundle,
    #[error("RTFD bundle refuses symbolic link '{name}'")]
    SymlinkRefused { name: String },
    #[error("RTFD bundle refuses nested directory '{name}'")]
    NestedDirectoryRefused { name: String },
    #[error("RTFD bundle is missing TXT.rtf")]
    MissingMainDocument,
    #[error("RTFD bundle contains unsafe attachment reference '{name}'")]
    InvalidEntryName { name: String },
    #[error("RTFD bundle exceeded the {resource} limit of {limit}")]
    LimitExceeded {
        resource: &'static str,
        limit: usize,
    },
    #[error("Could not read '{path}': {source}")]
    Io {
        path: String,
        #[source]
        source: std::io::Error,
    },
    #[error(transparent)]
    Memory(Box<IqlebError>),
    #[error(transparent)]
    Rtf(#[from] RtfReadError),
}

impl RtfdReadError {
    pub const fn kind(&self) -> &'static str {
        match self {
            Self::NotBundle | Self::MissingMainDocument => "malformed",
            Self::SymlinkRefused { .. }
            | Self::NestedDirectoryRefused { .. }
            | Self::InvalidEntryName { .. } => "unsafe-path",
            Self::LimitExceeded { .. } => "limit-exceeded",
            Self::Io { .. } => "io",
            Self::Memory(_) => "needs-memory",
            Self::Rtf(error) => error.kind(),
        }
    }
}

pub(crate) fn is_safe_attachment_name(name: &str) -> bool {
    !name.is_empty() && name != "." && name != ".." && !name.contains(['/', '\\', '\0'])
}

fn attachment<'a, T>(entries: &'a BTreeMap<String, T>, name: &str) -> Option<&'a T> {
    entries.get(name).or_else(|| {
        let normalizer = DecomposingNormalizerBorrowed::new_nfd();
        let wanted = normalizer.normalize(name);
        entries
            .iter()
            .find(|(entry, _)| normalizer.normalize(entry) == wanted)
            .map(|(_, value)| value)
    })
}

pub(crate) fn bundle_content_bytes(path: &Path) -> Result<u64, std::io::Error> {
    let clean: PathBuf = path.components().collect();
    let root = fs::symlink_metadata(&clean)?;
    if root.file_type().is_symlink() || !root.is_dir() {
        return Ok(root.len());
    }
    let mut total = 0u64;
    for (count, entry) in fs::read_dir(&clean)?.enumerate() {
        if count >= MAX_RTFD_ENTRIES {
            break;
        }
        let entry = entry?;
        if let Ok(meta) = entry.metadata() {
            if meta.is_file() {
                total = total.saturating_add(meta.len());
            }
        }
    }
    Ok(total)
}

pub fn read_rtfd_entries(
    txt_rtf: &[u8],
    attachments: &BTreeMap<String, &[u8]>,
) -> Result<RtfImportReport, RtfdReadError> {
    if txt_rtf.len() > MAX_RTFD_TXT_BYTES {
        return Err(RtfdReadError::LimitExceeded {
            resource: "TXT.rtf bytes",
            limit: MAX_RTFD_TXT_BYTES,
        });
    }
    if attachments.len() > MAX_RTFD_ENTRIES {
        return Err(RtfdReadError::LimitExceeded {
            resource: "bundle entries",
            limit: MAX_RTFD_ENTRIES,
        });
    }
    let mut total = txt_rtf.len();
    for (name, bytes) in attachments {
        if !is_safe_attachment_name(name) {
            return Err(RtfdReadError::InvalidEntryName { name: name.clone() });
        }
        if bytes.len() > MAX_RTFD_ATTACHMENT_BYTES {
            return Err(RtfdReadError::LimitExceeded {
                resource: "attachment bytes",
                limit: MAX_RTFD_ATTACHMENT_BYTES,
            });
        }
        total = total
            .checked_add(bytes.len())
            .filter(|&sum| sum <= MAX_RTFD_TOTAL_BYTES)
            .ok_or(RtfdReadError::LimitExceeded {
                resource: "bundle bytes",
                limit: MAX_RTFD_TOTAL_BYTES,
            })?;
    }
    read_resolving(txt_rtf, &Budget::for_conversion(Path::new("")), |name| {
        Ok(attachment(attachments, name).map(|bytes| bytes.to_vec()))
    })
}

fn read_resolving(
    txt: &[u8],
    budget: &Budget,
    mut fetch: impl FnMut(&str) -> Result<Option<Vec<u8>>, RtfdReadError>,
) -> Result<RtfImportReport, RtfdReadError> {
    let mut total = txt.len();
    let mut resolutions = 0usize;
    let mut failure: Option<RtfdReadError> = None;
    let mut resolve = |name: &str, in_cell: bool| -> Result<Option<Vec<u8>>, RtfdReadError> {
        if !is_safe_attachment_name(name) {
            return Err(RtfdReadError::InvalidEntryName {
                name: name.to_owned(),
            });
        }
        resolutions += 1;
        if resolutions > MAX_RTFD_ENTRIES {
            return Err(RtfdReadError::LimitExceeded {
                resource: "bundle attachment references",
                limit: MAX_RTFD_ENTRIES,
            });
        }
        if in_cell {
            return Ok(None);
        }
        let Some(bytes) = fetch(name)? else {
            return Ok(None);
        };
        total = total
            .checked_add(bytes.len())
            .filter(|&sum| sum <= MAX_RTFD_TOTAL_BYTES)
            .ok_or(RtfdReadError::LimitExceeded {
                resource: "bundle bytes",
                limit: MAX_RTFD_TOTAL_BYTES,
            })?;
        Ok(Some(bytes))
    };
    let mut resolver = |name: &str, in_cell: bool| {
        if failure.is_some() {
            return None;
        }
        resolve(name, in_cell).unwrap_or_else(|error| {
            failure = Some(error);
            None
        })
    };
    let report = read_with_attachments(txt, Some(&mut resolver), budget)?;
    failure.map_or(Ok(report), Err)
}

pub fn read_rtfd_bundle(path: &Path) -> Result<RtfImportReport, RtfdReadError> {
    let clean: PathBuf = path.components().collect();
    let root_meta = fs::symlink_metadata(&clean).map_err(|source| io_error(&clean, source))?;
    if root_meta.file_type().is_symlink() {
        let name = clean.file_name().map_or_else(
            || clean.display().to_string(),
            |s| s.to_string_lossy().into_owned(),
        );
        return Err(RtfdReadError::SymlinkRefused { name });
    }
    if !root_meta.is_dir() {
        return Err(RtfdReadError::NotBundle);
    }

    let mut entries: BTreeMap<String, PathBuf> = BTreeMap::new();
    let mut main_doc: Option<PathBuf> = None;
    let mut fallback_main_doc: Option<PathBuf> = None;
    let mut total_declared = 0usize;
    let mut count = 0usize;
    for entry in fs::read_dir(&clean).map_err(|source| io_error(&clean, source))? {
        count += 1;
        if count > MAX_RTFD_ENTRIES {
            return Err(RtfdReadError::LimitExceeded {
                resource: "bundle entries",
                limit: MAX_RTFD_ENTRIES,
            });
        }
        let entry = entry.map_err(|source| io_error(&clean, source))?;
        let file_name = entry.file_name().to_string_lossy().into_owned();
        let entry_path = entry.path();
        let kind = entry
            .file_type()
            .map_err(|source| io_error(&entry_path, source))?;
        if kind.is_symlink() {
            return Err(RtfdReadError::SymlinkRefused { name: file_name });
        }
        if kind.is_dir() {
            return Err(RtfdReadError::NestedDirectoryRefused { name: file_name });
        }
        if !kind.is_file() {
            continue;
        }
        let meta =
            fs::symlink_metadata(&entry_path).map_err(|source| io_error(&entry_path, source))?;
        let len = usize::try_from(meta.len()).unwrap_or(usize::MAX);
        total_declared = total_declared
            .checked_add(len)
            .filter(|&sum| sum <= MAX_RTFD_TOTAL_BYTES)
            .ok_or(RtfdReadError::LimitExceeded {
                resource: "bundle bytes",
                limit: MAX_RTFD_TOTAL_BYTES,
            })?;
        if file_name == "TXT.rtf" {
            main_doc = Some(entry_path);
        } else if file_name.eq_ignore_ascii_case("TXT.rtf") && fallback_main_doc.is_none() {
            fallback_main_doc = Some(entry_path);
        } else if file_name != ".DS_Store" {
            if len > MAX_RTFD_ATTACHMENT_BYTES {
                return Err(RtfdReadError::LimitExceeded {
                    resource: "attachment bytes",
                    limit: MAX_RTFD_ATTACHMENT_BYTES,
                });
            }
            entries.insert(file_name, entry_path);
        }
    }

    let txt_path = main_doc
        .or(fallback_main_doc)
        .ok_or(RtfdReadError::MissingMainDocument)?;
    let txt_bytes = read_bounded::<MAX_RTFD_TXT_BYTES>(&txt_path, "TXT.rtf bytes")?;
    let mut cache: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    let budget = Budget::for_conversion(&clean);
    read_resolving(&txt_bytes, &budget, |name| {
        if let Some(cached) = cache.get(name) {
            return Ok(Some(cached.clone()));
        }
        let Some(target) = attachment(&entries, name) else {
            return Ok(None);
        };
        let bytes = read_bounded::<MAX_RTFD_ATTACHMENT_BYTES>(target, "attachment bytes")?;
        cache.insert(name.to_owned(), bytes.clone());
        Ok(Some(bytes))
    })
    .map_err(|error| match error {
        RtfdReadError::Rtf(RtfReadError::NeedsMemory { needed }) => {
            RtfdReadError::Memory(Box::new(budget.refusal(MEMORY_STAGE, needed)))
        }
        error => error,
    })
}

fn io_error(path: &Path, source: std::io::Error) -> RtfdReadError {
    RtfdReadError::Io {
        path: path.display().to_string(),
        source,
    }
}

fn open_verified_regular_file(path: &Path) -> Result<File, RtfdReadError> {
    let name = || {
        path.file_name().map_or_else(
            || path.display().to_string(),
            |s| s.to_string_lossy().into_owned(),
        )
    };
    let pre = fs::symlink_metadata(path).map_err(|source| io_error(path, source))?;
    if pre.file_type().is_symlink() || !pre.is_file() {
        return Err(RtfdReadError::SymlinkRefused { name: name() });
    }
    let file = File::open(path).map_err(|source| io_error(path, source))?;
    let opened = file.metadata().map_err(|source| io_error(path, source))?;
    if !opened.is_file() {
        return Err(RtfdReadError::SymlinkRefused { name: name() });
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if (opened.dev(), opened.ino()) != (pre.dev(), pre.ino()) {
            return Err(RtfdReadError::SymlinkRefused { name: name() });
        }
    }
    Ok(file)
}

fn read_bounded<const LIMIT: usize>(
    path: &Path,
    resource: &'static str,
) -> Result<Vec<u8>, RtfdReadError> {
    let mut bytes = Vec::new();
    open_verified_regular_file(path)?
        .take(LIMIT as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|source| io_error(path, source))?;
    if bytes.len() > LIMIT {
        return Err(RtfdReadError::LimitExceeded {
            resource,
            limit: LIMIT,
        });
    }
    Ok(bytes)
}
