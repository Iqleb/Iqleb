use std::cell::RefCell;
use std::fs::File;
use std::io::{Error, ErrorKind, Read, Result, Seek, SeekFrom};
use std::path::Path;

use crate::IqlebError;

#[cfg(test)]
thread_local! {
    pub(super) static READS_LEFT: std::cell::Cell<u64> = const { std::cell::Cell::new(u64::MAX) };
    pub(super) static INTERRUPT_NEXT_READ: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

pub(super) struct Source {
    file: File,
    failed: RefCell<Option<Error>>,
}

impl Source {
    pub(super) fn scan<T>(
        path: &Path,
        body: impl FnOnce(&Source, u64) -> T,
    ) -> std::result::Result<T, IqlebError> {
        let unreadable = |error| IqlebError::read(path, error);
        let file = File::open(path).map_err(unreadable)?;
        let length = file.metadata().map_err(unreadable)?.len();
        let source = Source {
            file,
            failed: RefCell::new(None),
        };
        let found = body(&source, length);
        match source.failed.into_inner() {
            Some(error) => Err(unreadable(error)),
            None => Ok(found),
        }
    }

    fn read_file(&self, buffer: &mut [u8]) -> Result<usize> {
        #[cfg(test)]
        if READS_LEFT.replace(READS_LEFT.get().saturating_sub(1)) == 0 {
            return Err(Error::from_raw_os_error(5));
        }
        #[cfg(test)]
        if INTERRUPT_NEXT_READ.take() {
            return Err(ErrorKind::Interrupted.into());
        }
        (&self.file).read(buffer)
    }
}

impl Read for &Source {
    fn read(&mut self, buffer: &mut [u8]) -> Result<usize> {
        self.read_file(buffer).map_err(|error| {
            let kind = error.kind();
            if kind != ErrorKind::Interrupted {
                self.failed.borrow_mut().get_or_insert(error);
            }
            kind.into()
        })
    }
}

impl Seek for &Source {
    fn seek(&mut self, position: SeekFrom) -> Result<u64> {
        (&self.file).seek(position)
    }
}
