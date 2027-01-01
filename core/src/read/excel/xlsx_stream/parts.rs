use std::io::{BufReader, Read, Write};
use std::path::Path;
use std::sync::Arc;

use super::super::super::dimensions::{related_parts, resolve_part, RelatedParts};
use super::super::super::guard::{
    declared_size_damaged, expansion_ceiling, human_bytes,
    MAX_EXCEL_XLSX_STREAMING_UNCOMPRESSED_BYTES,
};
use super::super::cells::with_workbook_path;
use super::super::damaged_package;
use super::super::shared_strings::{self, SharedStrings};
use super::super::styles::{self, Classification};
use crate::{Detail, IqlebError};

pub(super) const MAX_STYLES_XML_BYTES: u64 = 16 * 1024 * 1024;

#[cfg(test)]
pub(crate) static RELATED_RESOLUTIONS: std::sync::Mutex<Vec<std::path::PathBuf>> =
    std::sync::Mutex::new(Vec::new());

pub(super) fn related_parts_of(path: &Path) -> Result<RelatedParts, IqlebError> {
    let mut archive = crate::shared_archive::open_archive(path)?;
    let resolve = |archive: &mut crate::shared_archive::Archive| {
        #[cfg(test)]
        RELATED_RESOLUTIONS
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push(path.to_path_buf());
        related_parts(archive)
    };
    match crate::shared_archive::memo(path) {
        Some(memo) => memo.related.get_or_init(|| resolve(&mut archive)).clone(),
        None => resolve(&mut archive),
    }
    .map_err(|fault| fault.into_error(path))
}

#[cfg(test)]
pub(crate) static STYLE_PARSES: std::sync::Mutex<Vec<std::path::PathBuf>> =
    std::sync::Mutex::new(Vec::new());

fn memoised_detail(error: IqlebError) -> Detail {
    match error {
        IqlebError::Io { .. } => Detail::foreign(error),
        other => Detail::read_refused(other),
    }
}

pub(super) fn styles_of(path: &Path, part: &str) -> Result<Arc<Vec<Classification>>, IqlebError> {
    let Some(memo) = crate::shared_archive::memo(path) else {
        return read_styles(path, part).map(Arc::new);
    };
    memo.styles
        .get_or_init(|| {
            read_styles(path, part)
                .map(Arc::new)
                .map_err(|error| match error {
                    IqlebError::ReadFailed { detail, .. } => detail,
                    other => memoised_detail(other),
                })
        })
        .clone()
        .map_err(|detail| IqlebError::ReadFailed {
            path: path.display().to_string(),
            detail,
        })
}

pub(super) fn read_styles(path: &Path, part: &str) -> Result<Vec<Classification>, IqlebError> {
    #[cfg(test)]
    STYLE_PARSES
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .push(path.to_path_buf());
    let mut archive = crate::shared_archive::open_archive(path)?;
    let entry = match archive.by_name(&resolve_part(&archive, part)) {
        Ok(entry) => entry,
        Err(zip::result::ZipError::FileNotFound) => return Ok(Vec::new()),
        Err(e) => return Err(IqlebError::read(path, e)),
    };
    let declared_size = entry.size();
    if declared_size_damaged(
        entry.compression(),
        entry.compressed_size(),
        declared_size,
        MAX_STYLES_XML_BYTES,
    ) {
        return Err(damaged_package(path));
    }
    read_styles_bounded(entry, declared_size).map_err(|err| with_workbook_path(err, path))
}

pub(super) fn read_styles_bounded(
    reader: impl Read,
    declared_size: u64,
) -> Result<Vec<Classification>, IqlebError> {
    if declared_size > MAX_STYLES_XML_BYTES {
        return Err(IqlebError::ReadFailed {
            path: String::new(),
            detail: Detail::workbook_over_limit(format!(
                "xl/styles.xml declared size ({declared_size} bytes) exceeds limit of {MAX_STYLES_XML_BYTES} bytes"
            )),
        });
    }
    let mut limited = reader.take(MAX_STYLES_XML_BYTES + 1);
    let table = styles::parse_styles_xml(BufReader::new(&mut limited))?;
    if limited.limit() == 0 {
        return Err(IqlebError::ReadFailed {
            path: String::new(),
            detail: Detail::workbook_over_limit(format!(
                "xl/styles.xml exceeds limit of {MAX_STYLES_XML_BYTES} bytes"
            )),
        });
    }
    Ok(table)
}

pub(super) fn shared_strings_of(path: &Path, part: &str) -> Result<Arc<SharedStrings>, IqlebError> {
    let Some(memo) = crate::shared_archive::memo(path) else {
        return read_shared_strings(path, part).map(Arc::new);
    };
    memo.strings
        .get_or_init(|| {
            read_shared_strings(path, part)
                .map(Arc::new)
                .map_err(|error| match error {
                    IqlebError::ReadFailed { detail, .. } => (false, detail),
                    IqlebError::WriteFailed { detail, .. } => (true, detail),
                    other => (false, memoised_detail(other)),
                })
        })
        .clone()
        .map_err(|(writing, detail)| {
            if writing {
                IqlebError::WriteFailed {
                    path: std::env::temp_dir().display().to_string(),
                    detail,
                }
            } else {
                IqlebError::ReadFailed {
                    path: path.display().to_string(),
                    detail,
                }
            }
        })
}

#[cfg(test)]
pub(crate) static TABLE_PARSES: std::sync::Mutex<Vec<std::path::PathBuf>> =
    std::sync::Mutex::new(Vec::new());

pub(super) fn read_shared_strings(path: &Path, part: &str) -> Result<SharedStrings, IqlebError> {
    #[cfg(test)]
    TABLE_PARSES
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .push(path.to_path_buf());
    let mut archive = crate::shared_archive::open_archive(path)?;
    let entry = match archive.by_name(&resolve_part(&archive, part)) {
        Ok(entry) => entry,
        Err(zip::result::ZipError::FileNotFound) => return Ok(SharedStrings::empty()),
        Err(e) => return Err(IqlebError::read(path, e)),
    };
    let declared_size = entry.size();
    let limit =
        expansion_ceiling(entry.compressed_size()).min(MAX_EXCEL_XLSX_STREAMING_UNCOMPRESSED_BYTES);
    if declared_size_damaged(
        entry.compression(),
        entry.compressed_size(),
        declared_size,
        limit,
    ) {
        return Err(damaged_package(path));
    }
    read_shared_strings_bounded(entry, declared_size, limit)
        .map_err(|err| with_workbook_path(err, path))
}

pub(super) fn read_shared_strings_bounded(
    reader: impl Read,
    declared_size: u64,
    limit: u64,
) -> Result<SharedStrings, IqlebError> {
    if declared_size > limit {
        return Err(IqlebError::ReadFailed {
            path: String::new(),
            detail: Detail::workbook_over_limit(format!(
                "the workbook's text table is {} but only {} is allowed for a file this size",
                human_bytes(declared_size),
                human_bytes(limit)
            )),
        });
    }
    let mut limited = reader.take(limit.saturating_add(1));
    let mut temp = crate::scratch::file().map_err(shared_strings_temp_failed)?;
    copy_without_byte_order_mark(&mut limited, &mut temp)?;
    if limited.limit() == 0 {
        return Err(IqlebError::ReadFailed {
            path: String::new(),
            detail: Detail::workbook_over_limit(format!(
                "the workbook's text table is larger than the {} allowed for a file this size",
                human_bytes(limit)
            )),
        });
    }
    shared_strings::from_temp_file(temp)
}

pub(super) fn shared_strings_temp_failed(cause: std::io::Error) -> IqlebError {
    IqlebError::temp_unusable("the workbook's text table", cause)
}

pub(super) fn text_table_unreadable(cause: std::io::Error) -> IqlebError {
    IqlebError::ReadFailed {
        path: String::new(),
        detail: Detail::foreign(cause),
    }
}

pub(super) fn copy_without_byte_order_mark(
    reader: &mut impl Read,
    writer: &mut impl Write,
) -> Result<(), IqlebError> {
    let mut head = Vec::with_capacity(3);
    reader
        .take(3)
        .read_to_end(&mut head)
        .map_err(text_table_unreadable)?;
    if head != b"\xEF\xBB\xBF" {
        writer
            .write_all(&head)
            .map_err(shared_strings_temp_failed)?;
    }
    let mut buffer = [0u8; 8192];
    loop {
        let read = match reader.read(&mut buffer) {
            Ok(0) => return Ok(()),
            Ok(read) => read,
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(text_table_unreadable(error)),
        };
        writer
            .write_all(&buffer[..read])
            .map_err(shared_strings_temp_failed)?;
    }
}
