use std::io::{self, Seek, SeekFrom, Write};

use crate::cancel::ConversionCancellation;

pub(crate) struct FirstFailure<'a, W> {
    inner: W,
    cancellation: Option<&'a ConversionCancellation>,
    failure: Option<io::Error>,
}

impl<'a, W> FirstFailure<'a, W> {
    pub(crate) fn new(inner: W, cancellation: &'a ConversionCancellation) -> Self {
        Self {
            inner,
            cancellation: Some(cancellation),
            failure: None,
        }
    }

    pub(crate) fn uncancellable(inner: W) -> Self {
        Self {
            inner,
            cancellation: None,
            failure: None,
        }
    }

    pub(crate) fn take_failure(&mut self) -> Option<io::Error> {
        self.failure.take()
    }

    pub(crate) fn inner(&self) -> &W {
        &self.inner
    }

    fn remember(&mut self, error: &io::Error) {
        self.failure = Some(match error.raw_os_error() {
            Some(code) => io::Error::from_raw_os_error(code),
            None => io::Error::new(error.kind(), error.to_string()),
        });
    }
}

impl<W: Write> Write for FirstFailure<'_, W> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if self.failure.is_some() {
            return Ok(buf.len());
        }
        let written = if self.cancellation.is_some_and(|c| c.is_cancelled()) {
            Err(io::Error::other("the conversion was cancelled"))
        } else {
            self.inner.write(buf)
        };
        if let Err(error) = &written {
            self.remember(error);
        }
        written
    }

    fn flush(&mut self) -> io::Result<()> {
        if self.failure.is_some() {
            return Ok(());
        }
        let flushed = self.inner.flush();
        if let Err(error) = &flushed {
            self.remember(error);
        }
        flushed
    }
}

impl<W: Seek> Seek for FirstFailure<'_, W> {
    fn seek(&mut self, position: SeekFrom) -> io::Result<u64> {
        self.inner.seek(position)
    }
}
