use std::io::Read;
use std::path::{Path, PathBuf};

use crate::archive::codec::{Codec, BUFFER_BYTES};
use crate::archive::entry::{ContainerInfo, Entry, EntryKind};
use crate::archive::error::{ReadError, Refusal};
use crate::archive::limits::ArchiveLimits;
use crate::archive::names::shown;
use crate::archive::pipeline::EntryReader;
use crate::cancel::ConversionCancellation;
use crate::document_security::expansion_ceiling;

const FIXED_BYTES: usize = 3 * BUFFER_BYTES + 64 * 1024;

pub struct CodecReader {
    codec: Codec,
    info: ContainerInfo,
    path: PathBuf,
    limits: ArchiveLimits,
    window: usize,
    entry: Option<Entry>,
    body: Option<Box<dyn Read>>,
}

fn entry_name(path: &Path) -> Vec<u8> {
    path.file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
        .into_bytes()
}

impl CodecReader {
    pub fn open(
        codec: Codec,
        path: &Path,
        named: &Path,
        limits: &ArchiveLimits,
        cancellation: &ConversionCancellation,
    ) -> Result<Self, ReadError> {
        let compressed = std::fs::metadata(path)?.len();
        if compressed == 0 {
            return Err(ReadError::Damaged(format!(
                "it is not a valid {} file: the file is empty",
                codec.format()
            )));
        }
        let ceiling = expansion_ceiling(compressed, limits.max_entry_bytes);
        let (mut decoder, window) = codec.open(path, limits, FIXED_BYTES, false)?;
        let budget = limits
            .memory_bytes
            .unwrap_or_else(crate::convert::resources::memory_share);
        let mut buffer = vec![0_u8; BUFFER_BYTES];
        let mut size = 0_u64;
        loop {
            if cancellation.is_cancelled() {
                return Err(ReadError::Cancelled);
            }
            let read = decoder
                .read(&mut buffer)
                .map_err(|error| codec.failure(error, budget))?;
            if read == 0 {
                break;
            }
            size += read as u64;
            if size > ceiling {
                return Err(ReadError::Refused(Refusal::EntryBytes {
                    path: path.display().to_string(),
                    entry: shown(&entry_name(named)),
                    bytes: size,
                    ceiling,
                }));
            }
        }
        let mut entry = Entry::new(entry_name(named), EntryKind::File, size);
        entry.compressed_size = Some(compressed);
        entry.method = codec.name();
        let mut info = ContainerInfo::new(codec.format());
        info.declared_entries = Some(1);
        info.declared_bytes = Some(size);
        Ok(Self {
            codec,
            info,
            path: path.to_path_buf(),
            limits: *limits,
            window,
            entry: Some(entry),
            body: None,
        })
    }
}

impl EntryReader for CodecReader {
    fn container(&self) -> &ContainerInfo {
        &self.info
    }

    fn next_entry(&mut self) -> Result<Option<Entry>, ReadError> {
        let Some(entry) = self.entry.take() else {
            return Ok(None);
        };
        self.body = Some(
            self.codec
                .open(&self.path, &self.limits, FIXED_BYTES, false)?
                .0,
        );
        Ok(Some(entry))
    }

    fn read_body(&mut self, buf: &mut [u8]) -> Result<usize, ReadError> {
        let budget = self
            .limits
            .memory_bytes
            .unwrap_or_else(crate::convert::resources::memory_share);
        match &mut self.body {
            Some(decoder) => decoder
                .read(buf)
                .map_err(|error| self.codec.failure(error, budget)),
            None => Ok(0),
        }
    }

    fn working_set_bytes(&self) -> usize {
        FIXED_BYTES + self.window
    }
}
