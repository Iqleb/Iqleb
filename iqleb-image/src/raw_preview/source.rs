use std::io::{Read, Seek, SeekFrom};

const MAX_READ_BYTES: u64 = 128 << 20;

pub(super) struct Source<R> {
    reader: R,
    length: u64,
}

impl<R: Read + Seek> Source<R> {
    pub(super) fn new(reader: R, length: u64) -> Self {
        Source { reader, length }
    }

    pub(super) fn length(&self) -> u64 {
        self.length
    }

    pub(super) fn read(&mut self, offset: u64, length: u64) -> Option<Vec<u8>> {
        if length > MAX_READ_BYTES || offset.checked_add(length)? > self.length {
            return None;
        }
        let mut bytes = Vec::new();
        bytes
            .try_reserve_exact(length.min(MAX_READ_BYTES) as usize)
            .ok()?;
        self.reader.seek(SeekFrom::Start(offset)).ok()?;
        (&mut self.reader)
            .take(length.min(MAX_READ_BYTES))
            .read_to_end(&mut bytes)
            .ok()?;
        (bytes.len() as u64 == length).then_some(bytes)
    }
}
