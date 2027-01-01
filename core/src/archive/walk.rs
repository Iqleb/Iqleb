use std::path::Path;

use super::catalog::Catalog;
use super::entry::{Entry, EntryKind};
use super::error::{ArchiveError, Refusal};
use super::limits::ArchiveLimits;
use super::names::shown;
use super::pipeline::{check_container, read_failure, EntryReader, Ledger, CHUNK_BYTES};
use crate::cancel::{self, ConversionCancellation};
use crate::convert::resources::memory_share;
use crate::IqlebError;

pub(crate) struct FileBody<'a, R: EntryReader> {
    reader: &'a mut R,
    input: &'a Path,
    entry: &'a [u8],
    declared: u64,
    read: u64,
    cancellation: &'a ConversionCancellation,
}

impl<R: EntryReader> FileBody<'_, R> {
    pub(crate) fn declared(&self) -> u64 {
        self.declared
    }

    pub(crate) fn read_some(&mut self, buffer: &mut [u8]) -> Result<usize, IqlebError> {
        self.cancellation.checkpoint(self.input, cancel::DECODE)?;
        let read = self
            .reader
            .read_body(buffer)
            .map_err(|error| read_failure(self.input, error))?;
        self.read += read as u64;
        if self.read > self.declared || (read == 0 && self.read != self.declared) {
            return Err(refuse(Refusal::SizeMismatch {
                path: self.input.display().to_string(),
                entry: shown(self.entry),
                declared: self.declared,
                actual: self.read,
            }));
        }
        Ok(read)
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Walked {
    pub(crate) taken: u64,
    pub(crate) ignored: u64,
}

fn refuse(refusal: Refusal) -> IqlebError {
    ArchiveError::Refused(refusal).into()
}

pub(crate) fn walk_files<R: EntryReader>(
    input: &Path,
    reader: &mut R,
    limits: &ArchiveLimits,
    cancellation: &ConversionCancellation,
    mut visit: impl FnMut(&[u8], &Entry, &mut FileBody<'_, R>) -> Result<bool, IqlebError>,
) -> Result<Walked, IqlebError> {
    let container = reader.container().clone();
    check_container(input, &container, limits).map_err(refuse)?;
    let mut ledger = Ledger {
        budget: limits.memory_bytes.unwrap_or_else(memory_share),
        peak: 0,
    };
    let mut catalog = Catalog::default();
    let mut walked = Walked::default();
    let mut entries = 0_u64;
    let mut declared_total = 0_u64;
    loop {
        cancellation.checkpoint(input, cancel::DECODE)?;
        let Some(entry) = reader
            .next_entry()
            .map_err(|error| read_failure(input, error))?
        else {
            return Ok(walked);
        };
        entries += 1;
        limits.check_count(input, entries).map_err(refuse)?;
        if entry.encrypted {
            return Err(refuse(Refusal::EncryptedEntry {
                path: input.display().to_string(),
                entry: shown(&entry.name),
            }));
        }
        let name = catalog
            .admit(input, &entry, limits.max_name_bytes)
            .map_err(refuse)?;
        ledger
            .charge(
                input,
                CHUNK_BYTES + reader.working_set_bytes() + catalog.bytes,
            )
            .map_err(refuse)?;
        if matches!(entry.kind, EntryKind::Directory) {
            continue;
        }
        if !matches!(entry.kind, EntryKind::File) {
            walked.ignored += 1;
            continue;
        }
        declared_total = declared_total.saturating_add(entry.size);
        limits
            .check_entry(input, &entry, declared_total)
            .map_err(refuse)?;
        let mut body = FileBody {
            reader: &mut *reader,
            input,
            entry: &entry.name,
            declared: entry.size,
            read: 0,
            cancellation,
        };
        if visit(&name, &entry, &mut body)? {
            walked.taken += 1;
        } else {
            walked.ignored += 1;
        }
    }
}
