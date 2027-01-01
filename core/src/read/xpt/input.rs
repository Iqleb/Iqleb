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
        expected: Detail::name("a SAS transport file"),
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
            "the file is truncated: it ends before the data its headers declare",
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
                "a SAS transport section",
                usize::try_from(len).unwrap_or(usize::MAX),
                MAX_READ_BYTES as usize,
            ));
        }
        self.file
            .seek(SeekFrom::Start(at))
            .map_err(|e| IqlebError::io(&self.path, e))?;
        charged_read_exact(&mut self.file, &self.budget, "a SAS transport section", len)
    }
}
