use std::fs::File;
use std::io::{Read, Seek, SeekFrom};

const CHUNK: usize = 256 * 1024;
const TAIL_BYTES: u64 = 2 << 20;

pub(super) struct Source {
    file: File,
    buffer: Vec<u8>,
    position: usize,
    consumed: u64,
    eof: bool,
}

impl Source {
    pub(super) fn new(file: File) -> Self {
        Self {
            file,
            buffer: Vec::new(),
            position: 0,
            consumed: 0,
            eof: false,
        }
    }

    pub(super) fn ensure(&mut self, wanted: usize) -> std::io::Result<bool> {
        while self.buffer.len() - self.position < wanted && !self.eof {
            if self.position >= CHUNK {
                self.buffer.drain(..self.position);
                self.position = 0;
            }
            let old = self.buffer.len();
            self.buffer.extend(std::iter::repeat_n(0, CHUNK));
            let read = self.file.read(&mut self.buffer[old..])?;
            self.buffer.truncate(old + read);
            if read == 0 {
                self.eof = true;
            }
        }
        Ok(self.buffer.len() - self.position >= wanted)
    }

    pub(super) fn data(&self) -> &[u8] {
        &self.buffer[self.position..]
    }

    pub(super) fn consume(&mut self, count: usize) {
        self.position += count;
        self.consumed += count as u64;
    }

    pub(super) fn discard_cut_end(&mut self) -> bool {
        let cut = self.data().iter().any(|byte| *byte != 0);
        self.consume(self.data().len());
        cut
    }

    pub(super) fn consumed(&self) -> u64 {
        self.consumed
    }

    pub(super) fn buffered(&self) -> usize {
        self.buffer.len()
    }
}

pub(super) fn read_tail(file: &mut File, size: u64) -> std::io::Result<(u64, Vec<u8>)> {
    let start = size.saturating_sub(TAIL_BYTES);
    file.seek(SeekFrom::Start(start))?;
    let mut data = Vec::new();
    file.take(TAIL_BYTES).read_to_end(&mut data)?;
    file.seek(SeekFrom::Start(0))?;
    Ok((start, data))
}
