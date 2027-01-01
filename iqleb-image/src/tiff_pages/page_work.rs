use std::cell::Cell;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::Path;

use super::errors::invalid_tiff;
use crate::ImageError;

const FIRST_READ: usize = 64;
const FILE_PASSES: u64 = 8;
const PAGE_BYTES: u64 = 64 * 1024;

thread_local! {
    static READ: Cell<u64> = const { Cell::new(0) };
    static PRODUCED: Cell<u64> = const { Cell::new(0) };
}

#[cfg(test)]
pub(super) fn bytes_read() -> u64 {
    READ.get()
}

pub(super) fn note_read(bytes: u64) {
    READ.set(READ.get().saturating_add(bytes));
}

pub(super) fn note_output(bytes: u64) {
    PRODUCED.set(PRODUCED.get().saturating_add(bytes));
}

pub(super) fn uncounted<T>(run: impl FnOnce() -> T) -> T {
    let (read, produced) = (READ.get(), PRODUCED.get());
    let result = run();
    READ.set(read);
    PRODUCED.set(produced);
    result
}

pub(super) fn refusal(path: &Path) -> ImageError {
    invalid_tiff(
        &path.display().to_string(),
        crate::authored(
            image::ImageFormat::Tiff,
            "reading its pages costs far more than the file holds".to_string(),
        ),
    )
}

pub(super) struct Ramp(usize);

impl Default for Ramp {
    fn default() -> Self {
        Self(FIRST_READ)
    }
}

impl Ramp {
    pub(super) fn read(
        &mut self,
        buffer: &mut [u8],
        read: impl FnOnce(&mut [u8]) -> io::Result<usize>,
    ) -> io::Result<usize> {
        let limit = buffer.len().min(self.0);
        let read = read(&mut buffer[..limit])?;
        self.0 = self.0.saturating_mul(2);
        note_read(read as u64);
        Ok(read)
    }
}

pub(super) struct Metered<R> {
    inner: R,
    ramp: Ramp,
}

impl<R> Metered<R> {
    pub(super) fn new(inner: R) -> Self {
        Self {
            inner,
            ramp: Ramp::default(),
        }
    }
}

impl<R: Read> Read for Metered<R> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let inner = &mut self.inner;
        self.ramp.read(buffer, |buffer| inner.read(buffer))
    }
}

impl<R: Seek> Seek for Metered<R> {
    fn seek(&mut self, position: SeekFrom) -> io::Result<u64> {
        self.ramp = Ramp::default();
        self.inner.seek(position)
    }
}

pub(super) struct PageWork {
    read: u64,
    produced: u64,
    allowed: u64,
}

impl PageWork {
    pub(super) fn new(length: u64) -> Self {
        Self {
            read: READ.get(),
            produced: PRODUCED.get(),
            allowed: length.saturating_mul(FILE_PASSES),
        }
    }

    pub(super) fn admit(&mut self, path: &Path) -> Result<(), ImageError> {
        let read = READ.get().saturating_sub(self.read);
        let produced = PRODUCED.get().saturating_sub(self.produced);
        if read > self.allowed.saturating_add(produced) {
            return Err(refusal(path));
        }
        self.allowed = self.allowed.saturating_add(PAGE_BYTES);
        Ok(())
    }
}
