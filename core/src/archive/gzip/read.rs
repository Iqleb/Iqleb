use std::io::Read;
use std::path::{Path, PathBuf};

use super::stream::{failure, Header, Members, BUFFER_BYTES};
use crate::archive::entry::{ContainerInfo, Entry, EntryKind, Timestamp};
use crate::archive::error::{ReadError, Refusal};
use crate::archive::limits::ArchiveLimits;
use crate::archive::names::shown;
use crate::archive::notes::ArchiveNote;
use crate::archive::pipeline::EntryReader;
use crate::cancel::ConversionCancellation;
use crate::document_security::expansion_ceiling;

const WORKING_BYTES: usize = 3 * BUFFER_BYTES + 64 * 1024;

pub struct GzipReader {
    info: ContainerInfo,
    path: PathBuf,
    entry: Option<Entry>,
    members: u64,
    body: Option<Members>,
}

fn entry_name(path: &Path, header: &Header) -> Vec<u8> {
    header
        .name
        .as_deref()
        .and_then(|name| name.rsplit(|byte| matches!(byte, b'/' | b'\\')).next())
        .filter(|name| !name.is_empty())
        .map_or_else(|| stem(path), <[u8]>::to_vec)
}

fn stem(path: &Path) -> Vec<u8> {
    path.file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
        .into_bytes()
}

impl GzipReader {
    pub fn open(
        path: &Path,
        named: &Path,
        limits: &ArchiveLimits,
        cancellation: &ConversionCancellation,
    ) -> Result<Self, ReadError> {
        let compressed = std::fs::metadata(path)?.len();
        if compressed == 0 {
            return Err(ReadError::Damaged(
                "it is not a valid GZIP file: the file is empty".to_string(),
            ));
        }
        let ceiling = expansion_ceiling(compressed, limits.max_entry_bytes);
        let mut members = Members::open(path)?;
        let mut buffer = vec![0_u8; BUFFER_BYTES];
        let mut size = 0_u64;
        loop {
            if cancellation.is_cancelled() {
                return Err(ReadError::Cancelled);
            }
            let read = members.read(&mut buffer).map_err(failure)?;
            if read == 0 {
                break;
            }
            size += read as u64;
            if size > ceiling {
                let header = members.header.clone().unwrap_or_default();
                return Err(ReadError::Refused(Refusal::EntryBytes {
                    path: path.display().to_string(),
                    entry: shown(&entry_name(named, &header)),
                    bytes: size,
                    ceiling,
                }));
            }
        }
        let header = members.header.take().unwrap_or_default();
        let mut entry = Entry::new(entry_name(named, &header), EntryKind::File, size);
        entry.compressed_size = Some(compressed);
        entry.method = "deflate";
        entry.modified = (header.mtime != 0).then(|| Timestamp {
            seconds: i64::from(header.mtime),
            nanos: 0,
        });
        let mut info = ContainerInfo::new("GZIP");
        info.declared_entries = Some(1);
        info.declared_bytes = Some(size);
        Ok(Self {
            info,
            path: path.to_path_buf(),
            entry: Some(entry),
            members: members.count,
            body: None,
        })
    }
}

impl EntryReader for GzipReader {
    fn container(&self) -> &ContainerInfo {
        &self.info
    }

    fn next_entry(&mut self) -> Result<Option<Entry>, ReadError> {
        let Some(entry) = self.entry.take() else {
            return Ok(None);
        };
        self.body = Some(Members::open(&self.path)?);
        Ok(Some(entry))
    }

    fn read_body(&mut self, buf: &mut [u8]) -> Result<usize, ReadError> {
        match &mut self.body {
            Some(members) => members.read(buf).map_err(failure),
            None => Ok(0),
        }
    }

    fn working_set_bytes(&self) -> usize {
        WORKING_BYTES
    }

    fn notes(&self) -> Vec<ArchiveNote> {
        if self.members > 1 {
            vec![ArchiveNote::GzipMembers {
                count: self.members,
            }]
        } else {
            Vec::new()
        }
    }
}
