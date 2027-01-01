use parquet::errors::Result;
use parquet::file::reader::{ChunkReader, Length};
use std::fs::File;
use std::io::{self, BufReader, Read};
use std::sync::Arc;

pub(crate) struct FlaggedFile {
    file: File,
    flags: Arc<[u64]>,
}

pub(crate) struct FlaggedRead {
    inner: BufReader<File>,
    position: u64,
    flags: Arc<[u64]>,
}

fn marked_compressed(byte: &mut u8) {
    *byte = *byte & 0xF0 | 0x01;
}

impl FlaggedFile {
    pub(crate) fn new(file: File, mut flags: Vec<u64>) -> Self {
        flags.sort_unstable();
        Self {
            file,
            flags: flags.into(),
        }
    }
}

impl Length for FlaggedFile {
    fn len(&self) -> u64 {
        self.file.len()
    }
}

impl ChunkReader for FlaggedFile {
    type T = FlaggedRead;

    fn get_read(&self, start: u64) -> Result<FlaggedRead> {
        Ok(FlaggedRead {
            inner: self.file.get_read(start)?,
            position: start,
            flags: self.flags.clone(),
        })
    }

    fn get_bytes(&self, start: u64, length: usize) -> Result<bytes::Bytes> {
        let mut buffer = vec![0; length];
        self.get_read(start)?.read_exact(&mut buffer)?;
        Ok(buffer.into())
    }
}

impl Read for FlaggedRead {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let read = self.inner.read(buf)?;
        let end = self.position + read as u64;
        let first = self.flags.partition_point(|at| *at < self.position);
        let last = self.flags.partition_point(|at| *at < end);
        for at in &self.flags[first..last] {
            marked_compressed(&mut buf[(at - self.position) as usize]);
        }
        self.position = end;
        Ok(read)
    }
}

#[cfg(test)]
mod tests;
