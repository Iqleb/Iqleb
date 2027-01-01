use std::fs::File;
use std::io::{Seek, SeekFrom};
use std::path::{Path, PathBuf};

use crate::convert::admission::too_large;
use crate::read::guard::{charged_read_exact, Budget, Charged};
use crate::{Detail, IqlebError};

pub(super) const MAX_READ_BYTES: u64 = 256 * 1024 * 1024;

pub(super) fn invalid(path: &Path, detail: impl ToString) -> IqlebError {
    IqlebError::InvalidData {
        path: path.display().to_string(),
        expected: Detail::name("a Stata data file"),
        detail: Detail::read_refused(detail),
    }
}

pub(super) struct Input {
    file: File,
    path: PathBuf,
    budget: Budget,
    pub(super) len: u64,
}

impl Input {
    pub(super) fn open(path: &Path, budget: Budget) -> Result<Self, IqlebError> {
        let file = File::open(path).map_err(|e| IqlebError::io(path, e))?;
        let len = file.metadata().map_err(|e| IqlebError::io(path, e))?.len();
        Ok(Self {
            file,
            path: path.to_path_buf(),
            budget,
            len,
        })
    }

    pub(super) fn path(&self) -> &Path {
        &self.path
    }

    pub(super) fn truncated(&self) -> IqlebError {
        invalid(
            &self.path,
            "the file is truncated: it ends before the data its header declares",
        )
    }

    pub(super) fn damaged(&self, what: &str) -> IqlebError {
        invalid(&self.path, format!("the {what} is damaged"))
    }

    pub(super) fn read(&mut self, at: u64, len: u64) -> Result<Charged<Vec<u8>>, IqlebError> {
        if at.checked_add(len).is_none_or(|end| end > self.len) {
            return Err(self.truncated());
        }
        if len > MAX_READ_BYTES {
            return Err(too_large(
                &self.path,
                "a Stata section",
                usize::try_from(len).unwrap_or(usize::MAX),
                MAX_READ_BYTES as usize,
            ));
        }
        self.file
            .seek(SeekFrom::Start(at))
            .map_err(|e| IqlebError::io(&self.path, e))?;
        charged_read_exact(&mut self.file, &self.budget, "a Stata section", len)
    }
}

pub(super) struct Cursor<'a> {
    bytes: &'a [u8],
    at: usize,
    pub(super) big_endian: bool,
}

impl<'a> Cursor<'a> {
    pub(super) fn new(bytes: &'a [u8], big_endian: bool) -> Self {
        Self {
            bytes,
            at: 0,
            big_endian,
        }
    }

    pub(super) fn position(&self) -> usize {
        self.at
    }

    pub(super) fn take(&mut self, len: usize) -> Option<&'a [u8]> {
        let end = self.at.checked_add(len)?;
        let slice = self.bytes.get(self.at..end)?;
        self.at = end;
        Some(slice)
    }

    pub(super) fn tag(&mut self, tag: &str) -> Option<()> {
        (self.take(tag.len())? == tag.as_bytes()).then_some(())
    }

    pub(super) fn uint(&mut self, width: usize) -> Option<u64> {
        let slice = self.take(width)?;
        Some(uint_of(slice, self.big_endian))
    }
}

pub(super) fn uint_of(slice: &[u8], big_endian: bool) -> u64 {
    let fold = |acc: u64, byte: &u8| (acc << 8) | u64::from(*byte);
    if big_endian {
        slice.iter().fold(0, fold)
    } else {
        slice.iter().rev().fold(0, fold)
    }
}
