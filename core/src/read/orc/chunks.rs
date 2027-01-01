use bytes::Bytes;
use orc_rust::reader::ChunkReader;
use std::fs::File;
use std::io::{self, BufReader, Read, Seek, SeekFrom};
use std::ops::Range;

pub(super) const MAX_ORC_CHUNK_BYTES: u64 = 256 * 1024 * 1024;

pub(super) struct GuardedFile {
    pub(super) file: File,
    pub(super) file_len: u64,
    pub(super) patched: Option<(u64, u64, Bytes)>,
    pub(super) streams: Range<u64>,
    chunk_limit: u64,
}

impl GuardedFile {
    pub(super) fn new(file: File, file_len: u64, chunk_limit: u64) -> Self {
        Self {
            file,
            file_len,
            patched: None,
            streams: 0..0,
            chunk_limit,
        }
    }

    pub(super) fn check_range(&self, offset: u64, length: u64) -> io::Result<()> {
        let end = offset.checked_add(length).ok_or_else(|| {
            io::Error::new(io::ErrorKind::InvalidData, "ORC chunk range overflows")
        })?;
        let inside = self.streams.contains(&offset) && end <= self.streams.end;
        if length > self.chunk_limit && !inside {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("ORC chunk exceeds the {}-byte limit", self.chunk_limit),
            ));
        }
        if end > self.file_len {
            return Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "ORC chunk extends past the file",
            ));
        }
        Ok(())
    }
}

impl ChunkReader for GuardedFile {
    type T = BufReader<File>;

    fn len(&self) -> u64 {
        self.file_len
    }

    fn get_read(&self, offset_from_start: u64) -> io::Result<Self::T> {
        if offset_from_start > self.file_len {
            return Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "ORC read offset extends past the file",
            ));
        }
        let mut file = self.file.try_clone()?;
        file.seek(SeekFrom::Start(offset_from_start))?;
        Ok(BufReader::new(file))
    }

    fn get_bytes(&self, offset_from_start: u64, length: u64) -> io::Result<Bytes> {
        if let Some((offset, len, bytes)) = &self.patched {
            if (*offset, *len) == (offset_from_start, length) {
                return Ok(bytes.clone());
            }
        }
        self.check_range(offset_from_start, length)?;
        let length = usize::try_from(length).map_err(|_| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                "ORC chunk is too large for this platform",
            )
        })?;
        let mut bytes = vec![0u8; length];
        let mut file = self.file.try_clone()?;
        file.seek(SeekFrom::Start(offset_from_start))?;
        file.read_exact(&mut bytes)?;
        Ok(Bytes::from(bytes))
    }
}
