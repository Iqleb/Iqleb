use std::cell::{Cell, RefCell};
use std::fs::File;
use std::io::{self, Seek, SeekFrom, Write};
use std::path::Path;
#[cfg(test)]
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::{Arc, PoisonError};

use zip::write::SimpleFileOptions;
use zip::ZipWriter;

use super::super::guard::{
    check_zip_expansion, expansion_ceiling, human_bytes,
    MAX_EXCEL_XLSX_STREAMING_UNCOMPRESSED_BYTES,
};
use crate::claim::{open_for_write, staged_temp};
use crate::document_security::{SafetyCode, SafetyError, XmlDecoder};
use crate::shared_archive::Staged;
use crate::{Detail, IqlebError, Ours};

fn is_xml_part(name: &str) -> bool {
    name.ends_with(".xml") || name.ends_with(".rels")
}

fn starts_like_utf16(head: [u8; 2]) -> bool {
    matches!(
        head,
        [0xFF, 0xFE] | [0xFE, 0xFF] | [0x3C, 0x00] | [0x00, 0x3C]
    )
}

fn refusal(path: &Path, error: io::Error) -> IqlebError {
    match error
        .get_ref()
        .and_then(|source| source.downcast_ref::<SafetyError>())
    {
        Some(safety) => IqlebError::InvalidData {
            path: path.display().to_string(),
            expected: Detail::ours(Ours::TabularData),
            detail: match safety.code() {
                SafetyCode::Io => Detail::foreign(safety.detail()),
                _ => Detail::workbook_damaged(safety.detail()),
            },
        },
        None => IqlebError::read(path, error),
    }
}

#[cfg(test)]
pub(crate) static PROBES: std::sync::Mutex<Vec<PathBuf>> = std::sync::Mutex::new(Vec::new());

pub(super) fn stage(path: &Path) -> Result<Staged, IqlebError> {
    let Some(memo) = crate::shared_archive::memo(path) else {
        let staged = probe(path)?;
        if let Some(file) = &staged {
            crate::shared_archive::adopt(path, file);
        }
        return Ok(staged);
    };
    let mut slot = memo.staged.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(staged) = slot.as_ref() {
        return Ok(staged.clone());
    }
    let staged = probe(path)?;
    if let Some(file) = &staged {
        crate::shared_archive::share_staged(file.path());
    }
    *slot = Some(staged.clone());
    Ok(staged)
}

fn probe(path: &Path) -> Result<Staged, IqlebError> {
    #[cfg(test)]
    PROBES
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .push(path.to_path_buf());
    let Ok(mut archive) = crate::shared_archive::open(path) else {
        return Ok(None);
    };
    let utf16: Vec<bool> = (0..archive.len())
        .map(|index| {
            archive.by_index(index).is_ok_and(|mut entry| {
                let mut head = [0u8; 2];
                entry.name().is_ok_and(|name| is_xml_part(&name))
                    && io::Read::read_exact(&mut entry, &mut head).is_ok()
                    && starts_like_utf16(head)
            })
        })
        .collect();
    if !utf16.contains(&true) {
        return Ok(None);
    }
    check_zip_expansion(path, MAX_EXCEL_XLSX_STREAMING_UNCOMPRESSED_BYTES)?;
    let staged = staged_temp().map_err(temp_copy_failed)?;
    let shared = Rc::new(Shared::default());
    let sink = Sink {
        file: open_for_write(&staged).map_err(temp_copy_failed)?,
        shared: shared.clone(),
    };
    let mut zip = ZipWriter::new(sink);
    let outcome = match copy_parts(path, &mut archive, &utf16, &mut zip) {
        Ok(()) => zip
            .finish()
            .map(drop)
            .map_err(|error| IqlebError::read(path, error)),
        Err(error) => {
            shared.quiet.set(true);
            drop(zip);
            Err(error)
        }
    };
    match (outcome, shared.cause.take()) {
        (_, Some(cause)) => Err(temp_copy_failed(cause)),
        (outcome, None) => outcome.map(|()| Some(Arc::new(staged))),
    }
}

fn copy_parts(
    path: &Path,
    archive: &mut crate::shared_archive::Archive,
    utf16: &[bool],
    zip: &mut ZipWriter<Sink>,
) -> Result<(), IqlebError> {
    for (index, &decode) in utf16.iter().enumerate() {
        if !decode {
            let entry = archive
                .by_index_raw(index)
                .map_err(|error| IqlebError::read(path, error))?;
            zip.raw_copy_file(entry)
                .map_err(|error| IqlebError::read(path, error))?;
            continue;
        }
        let entry = archive
            .by_index(index)
            .map_err(|error| IqlebError::read(path, error))?;
        let name = entry
            .name()
            .map_err(|error| IqlebError::read(path, error))?
            .into_owned();
        let limit = expansion_ceiling(entry.compressed_size())
            .min(MAX_EXCEL_XLSX_STREAMING_UNCOMPRESSED_BYTES);
        zip.start_file(&name, SimpleFileOptions::default().large_file(true))
            .map_err(|error| IqlebError::read(path, error))?;
        let mut decoded = io::Read::take(XmlDecoder::new(entry, &name), limit.saturating_add(1));
        let written = io::copy(&mut decoded, zip).map_err(|error| refusal(path, error))?;
        if written > limit {
            return Err(IqlebError::DecompressionBomb {
                path: path.display().to_string(),
                expanded: format!("more than {}", human_bytes(limit)),
                limit: human_bytes(limit),
            });
        }
    }
    Ok(())
}

fn temp_copy_failed(cause: impl ToString) -> IqlebError {
    IqlebError::temp_unusable("the temporary UTF-8 copy of this UTF-16 workbook", cause)
}

#[derive(Default)]
struct Shared {
    cause: RefCell<Option<String>>,
    quiet: Cell<bool>,
}

struct Sink {
    file: File,
    shared: Rc<Shared>,
}

impl Sink {
    fn muted(&self) -> bool {
        self.shared.quiet.get() || self.shared.cause.borrow().is_some()
    }

    fn record<T>(&self, result: io::Result<T>) -> io::Result<T> {
        if let Err(error) = &result {
            self.shared
                .cause
                .borrow_mut()
                .get_or_insert_with(|| error.to_string());
        }
        result
    }
}

impl Write for Sink {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if self.muted() {
            return Ok(buf.len());
        }
        let result = self.file.write(buf);
        self.record(result)
    }

    fn flush(&mut self) -> io::Result<()> {
        if self.muted() {
            return Ok(());
        }
        let result = self.file.flush();
        self.record(result)
    }
}

impl Seek for Sink {
    fn seek(&mut self, position: SeekFrom) -> io::Result<u64> {
        let result = self.file.seek(position);
        self.record(result)
    }
}
