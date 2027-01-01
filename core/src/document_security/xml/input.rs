use std::io::{self, ErrorKind, Read};

use super::READ_CHECKPOINT_BYTES;
use crate::document_security::error::charge;
use crate::document_security::{SafetyCode, SafetyError, WorkControl};

pub(super) fn map_xml_error(error: quick_xml::Error, part: &str) -> SafetyError {
    if let quick_xml::Error::Io(io_error) = &error {
        if let Some(safety) = io_error
            .get_ref()
            .and_then(|source| source.downcast_ref::<SafetyError>())
        {
            return safety.clone();
        }
    }
    let detail = match error {
        quick_xml::Error::Encoding(_) => "the XML is not valid UTF-8".to_owned(),
        quick_xml::Error::Io(_) => "the XML could not be read".to_owned(),
        _ => "the XML is damaged".to_owned(),
    };
    SafetyError::new(SafetyCode::Malformed, "xml", format!("{part}: {detail}"))
}

pub(super) struct XmlInput<'a, R> {
    inner: R,
    max_bytes: u64,
    control: &'a WorkControl,
    bytes_read: u64,
}

impl<'a, R> XmlInput<'a, R> {
    pub(super) fn new(inner: R, max_bytes: u64, control: &'a WorkControl) -> Self {
        Self {
            inner,
            max_bytes,
            control,
            bytes_read: 0,
        }
    }

    pub(super) fn bytes_read(&self) -> u64 {
        self.bytes_read
    }
}

impl<R: Read> Read for XmlInput<'_, R> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        self.control.checkpoint().map_err(safety_io)?;
        if buffer.is_empty() {
            return Ok(0);
        }

        let allowed = self.max_bytes.saturating_sub(self.bytes_read);
        let request = if allowed == 0 {
            1
        } else {
            buffer
                .len()
                .min(READ_CHECKPOINT_BYTES)
                .min(usize::try_from(allowed).unwrap_or(usize::MAX))
        };
        let read = self.inner.read(&mut buffer[..request])?;
        if read == 0 {
            return Ok(0);
        }
        let read_u64 = u64::try_from(read).unwrap_or(u64::MAX);
        charge(
            &mut self.bytes_read,
            read_u64,
            self.max_bytes,
            "xml",
            "XML part bytes",
        )
        .map_err(safety_io)?;
        Ok(read)
    }
}

fn safety_io(error: SafetyError) -> io::Error {
    io::Error::new(ErrorKind::InvalidData, error)
}
