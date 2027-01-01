use std::fs::File;
use std::io::{self, ErrorKind, Read};

use zip::ZipArchive;

use super::READ_CHECKPOINT_BYTES;
use crate::document_security::error::charge;
use crate::document_security::{
    expansion_ceiling, PackageLimits, SafetyCode, SafetyError, WorkControl,
};

pub(crate) struct BoundedEntryReader<'a, R> {
    inner: R,
    part: &'a str,
    entry_limit: u64,
    package_limit: u64,
    entry_bytes: u64,
    package_bytes: &'a mut u64,
    control: &'a WorkControl,
}

impl<'a, R> BoundedEntryReader<'a, R> {
    pub(crate) fn new(
        inner: R,
        part: &'a str,
        entry_limit: u64,
        package_limit: u64,
        package_bytes: &'a mut u64,
        control: &'a WorkControl,
    ) -> Self {
        Self {
            inner,
            part,
            entry_limit,
            package_limit,
            entry_bytes: 0,
            package_bytes,
            control,
        }
    }

    pub(crate) fn entry_bytes(&self) -> u64 {
        self.entry_bytes
    }
}

impl<R: Read> Read for BoundedEntryReader<'_, R> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        self.control.checkpoint().map_err(safety_io)?;
        if buffer.is_empty() {
            return Ok(0);
        }
        let entry_remaining = self.entry_limit.saturating_sub(self.entry_bytes);
        let package_remaining = self.package_limit.saturating_sub(*self.package_bytes);
        let allowed = entry_remaining.min(package_remaining);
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
        self.entry_bytes = self.entry_bytes.checked_add(read_u64).ok_or_else(|| {
            safety_io(SafetyError::limit(
                "zip-stream",
                "actual ZIP entry expansion",
                u64::MAX,
                self.entry_limit,
            ))
        })?;
        if self.entry_bytes > self.entry_limit {
            return Err(safety_io(SafetyError::target(
                SafetyCode::LimitExceeded,
                "zip-stream",
                self.part,
                "actual ZIP entry expansion exceeds its limit",
            )));
        }
        charge(
            self.package_bytes,
            read_u64,
            self.package_limit,
            "zip-stream",
            "actual ZIP package expansion",
        )
        .map_err(safety_io)?;
        Ok(read)
    }
}

fn safety_io(error: SafetyError) -> io::Error {
    io::Error::new(ErrorKind::InvalidData, error)
}

pub(crate) fn read_part(
    archive: &mut ZipArchive<File>,
    part: &str,
    stage: &'static str,
    input_len: u64,
    limits: &PackageLimits,
    package_bytes: &mut u64,
    control: &WorkControl,
) -> Result<Vec<u8>, SafetyError> {
    control.checkpoint()?;
    let malformed = |detail| SafetyError::target(SafetyCode::Malformed, stage, part, detail);
    let file = archive
        .by_name(part)
        .map_err(|error| malformed(format!("the package part could not be opened: {error}")))?;
    let entry_limit = expansion_ceiling(file.compressed_size(), limits.max_entry_bytes);
    let package_limit = expansion_ceiling(input_len, limits.max_expanded_bytes);
    let expected = file.size();
    let mut reader = BoundedEntryReader::new(
        file,
        part,
        entry_limit,
        package_limit,
        package_bytes,
        control,
    );
    let mut bytes = Vec::new();
    io::copy(&mut reader, &mut bytes).map_err(|error| {
        error
            .get_ref()
            .and_then(|source| source.downcast_ref::<SafetyError>())
            .cloned()
            .unwrap_or_else(|| malformed(error.to_string()))
    })?;
    if reader.entry_bytes() != expected {
        return Err(malformed(
            "the part's decoded byte count disagrees with its central-directory size".into(),
        ));
    }
    Ok(bytes)
}
