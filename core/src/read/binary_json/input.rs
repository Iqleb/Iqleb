use std::io::{ErrorKind, Read};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use crate::read::json::MAX_JSON_RECORD_BYTES;

#[cfg(test)]
mod tests;

#[cfg(test)]
thread_local! {
    static BUFFER_STEPS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

pub(crate) const MAX_DECODE_DEPTH: u32 = 128;

pub(crate) const MAX_RECORD_VALUES: u32 = 1 << 20;

const TAKE_CHUNK: usize = 64 * 1024;

pub(super) enum Fault {
    Io(std::io::Error),
    Bad(String),
}

impl Fault {
    pub(super) fn bad(message: impl Into<String>) -> Self {
        Fault::Bad(message.into())
    }
}

impl From<std::io::Error> for Fault {
    fn from(error: std::io::Error) -> Self {
        if error.kind() == ErrorKind::UnexpectedEof {
            Fault::bad("the file ends inside a value")
        } else {
            Fault::Io(error)
        }
    }
}

pub(super) struct Input<R> {
    inner: R,
    remaining: u64,
    consumed: u64,
    record_left: usize,
    values_left: u32,
    peeked: Option<u8>,
    counter: Arc<AtomicU64>,
}

impl<R: Read> Input<R> {
    pub(super) fn new(inner: R, length: u64, counter: Arc<AtomicU64>) -> Self {
        Self {
            inner,
            remaining: length,
            consumed: 0,
            record_left: MAX_JSON_RECORD_BYTES,
            values_left: MAX_RECORD_VALUES,
            peeked: None,
            counter,
        }
    }

    pub(super) fn offset(&self) -> u64 {
        self.consumed
    }

    pub(super) fn remaining(&self) -> u64 {
        self.remaining
    }

    pub(super) fn begin_record(&mut self) {
        self.record_left = MAX_JSON_RECORD_BYTES;
        self.values_left = MAX_RECORD_VALUES;
    }

    pub(super) fn count_value(&mut self) -> Result<(), Fault> {
        self.values_left = self.values_left.checked_sub(1).ok_or_else(|| {
            Fault::bad(format!(
                "a record holds more than {MAX_RECORD_VALUES} values"
            ))
        })?;
        Ok(())
    }

    fn charge(&mut self, count: u64) -> Result<(), Fault> {
        if count > self.remaining {
            return Err(Fault::bad(format!(
                "a length of {count} bytes runs past the end of the file"
            )));
        }
        match usize::try_from(count) {
            Ok(size) if size <= self.record_left => {
                self.record_left -= size;
                self.remaining -= count;
                self.consumed += count;
                self.counter.store(self.consumed, Ordering::Relaxed);
                Ok(())
            }
            _ => Err(Fault::bad(format!(
                "a record is larger than the {MAX_JSON_RECORD_BYTES}-byte limit"
            ))),
        }
    }

    fn fill(&mut self, out: &mut [u8]) -> Result<(), Fault> {
        let mut start = 0;
        if !out.is_empty() {
            if let Some(byte) = self.peeked.take() {
                out[0] = byte;
                start = 1;
            }
        }
        while start < out.len() {
            match self.inner.read(&mut out[start..]) {
                Ok(0) => return Err(Fault::bad("the file ends inside a value")),
                Ok(read) => start += read,
                Err(error) if error.kind() == ErrorKind::Interrupted => {}
                Err(error) => return Err(error.into()),
            }
        }
        Ok(())
    }

    pub(super) fn peek(&mut self) -> Result<Option<u8>, Fault> {
        if self.peeked.is_none() && self.remaining > 0 {
            let mut byte = [0u8; 1];
            self.inner.read_exact(&mut byte)?;
            self.peeked = Some(byte[0]);
        }
        Ok(self.peeked)
    }

    pub(super) fn byte(&mut self) -> Result<u8, Fault> {
        self.take_array::<1>().map(|[byte]| byte)
    }

    pub(super) fn take_array<const N: usize>(&mut self) -> Result<[u8; N], Fault> {
        self.charge(N as u64)?;
        let mut out = [0u8; N];
        self.fill(&mut out)?;
        Ok(out)
    }

    pub(super) fn take(&mut self, count: u64) -> Result<Vec<u8>, Fault> {
        self.charge(count)?;
        let count = count as usize;
        let mut out = Vec::new();
        while out.len() < count {
            let mut chunk = vec![0u8; (count - out.len()).min(TAKE_CHUNK)];
            #[cfg(test)]
            BUFFER_STEPS.set(BUFFER_STEPS.get() + chunk.len());
            self.fill(&mut chunk)?;
            out.append(&mut chunk);
        }
        Ok(out)
    }
}
