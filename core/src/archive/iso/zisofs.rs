use std::fs::File;
use std::io::{Read, Seek, SeekFrom};

use flate2::read::ZlibDecoder;

use super::le32;
use super::record::damaged;
use crate::archive::error::ReadError;
use crate::archive::stream_failure;

pub(super) const WORKING_BYTES: usize = 256 * 1024;
const MAGIC: [u8; 8] = [0x37, 0xe4, 0x53, 0x96, 0xc9, 0xdb, 0xd6, 0x07];

const MAX_BLOCK: u64 = 1 << 17;

#[derive(Clone, Copy)]
pub(super) struct Form {
    header_words: u8,
    block_log2: u8,
    pub(super) size: u32,
}

impl Form {
    pub(super) fn parse(field: &[u8]) -> Option<Self> {
        let supported = field.len() >= 16 && &field[4..6] == b"pz" && (15..=17).contains(&field[7]);
        supported.then(|| Self {
            header_words: field[6],
            block_log2: field[7],
            size: le32(field, 8),
        })
    }
}

pub(super) struct Unpacker {
    form: Form,
    start: u64,
    stored: u64,
    pointer: u64,
    left: u64,
    block: Vec<u8>,
    at: usize,
}

impl Unpacker {
    pub(super) fn new(form: Form, (start, stored): (u64, u64)) -> Self {
        Self {
            form,
            start,
            stored,
            pointer: 0,
            left: u64::from(form.size),
            block: Vec::new(),
            at: 0,
        }
    }

    pub(super) fn read(&mut self, file: &mut File, buf: &mut [u8]) -> Result<usize, ReadError> {
        if self.at == self.block.len() && self.left > 0 {
            self.next_block(file)?;
        }
        let read = (&self.block[self.at..]).read(buf)?;
        self.at += read;
        Ok(read)
    }

    fn next_block(&mut self, file: &mut File) -> Result<(), ReadError> {
        if self.pointer == 0 {
            let header: [u8; 14] = self.stored_bytes(file, 0)?;
            if header[..8] != MAGIC
                || le32(&header, 8) != self.form.size
                || header[12..] != [self.form.header_words, self.form.block_log2]
            {
                return Err(damaged("a zisofs file's header does not match its entry"));
            }
            self.pointer = u64::from(self.form.header_words) * 4;
        }
        let pointers: [u8; 8] = self.stored_bytes(file, self.pointer)?;
        self.pointer += 4;
        let (from, to) = (u64::from(le32(&pointers, 0)), u64::from(le32(&pointers, 4)));
        if from > to || to > self.stored {
            return Err(damaged("a zisofs block lies outside its file"));
        }
        if to - from > 2 << self.form.block_log2 {
            return Err(damaged(
                "a zisofs block is stored in more bytes than it can need",
            ));
        }
        let want = self.left.min(1 << self.form.block_log2);
        self.block.clear();
        self.at = 0;
        if from == to {
            self.block.resize(want.min(MAX_BLOCK) as usize, 0);
        } else {
            file.seek(SeekFrom::Start(self.start + from))?;
            ZlibDecoder::new(file.take(to - from))
                .take(MAX_BLOCK + 1)
                .take(want + 1)
                .read_to_end(&mut self.block)
                .map_err(stream_failure)?;
        }
        if self.block.len() as u64 != want {
            return Err(damaged("a zisofs block has the wrong length"));
        }
        self.left -= want;
        Ok(())
    }

    fn stored_bytes<const N: usize>(&self, file: &mut File, at: u64) -> Result<[u8; N], ReadError> {
        if at + N as u64 > self.stored {
            return Err(damaged("a zisofs file is cut short"));
        }
        let mut bytes = [0; N];
        file.seek(SeekFrom::Start(self.start + at))?;
        file.read_exact(&mut bytes).map_err(stream_failure)?;
        Ok(bytes)
    }
}
