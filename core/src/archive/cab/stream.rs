use std::fs::File;
use std::io::{BufReader, Read, Seek, SeekFrom};

use flate2::{Decompress, FlushDecompress, Status};

use super::{le16, le32};
use crate::archive::error::ReadError;
use crate::archive::stream_failure;

const DATA_HEADER_BYTES: usize = 8;
const WINDOW_BYTES: usize = 32 * 1024;
const MAX_BLOCK_BYTES: usize = WINDOW_BYTES;
const MAX_PACKED_BYTES: u64 = 0xffff;
const MAX_UNPACKED_BYTES: usize = 2 * WINDOW_BYTES + 1;
const MSZIP_SIGNATURE: &[u8] = b"CK";
pub(super) const WORKING_BYTES: usize = 4 * WINDOW_BYTES + 0xffff + 64 * 1024;

#[cfg(test)]
thread_local! {
    pub(super) static STEPS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Method {
    Stored,
    Mszip,
}

impl Method {
    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Stored => "stored",
            Self::Mszip => "mszip",
        }
    }
}

pub(super) struct FolderStream {
    file: BufReader<File>,
    method: Method,
    blocks_left: u16,
    data_reserve: u8,
    history: Vec<u8>,
    packed: Vec<u8>,
    window: Vec<u8>,
    unpacked: Vec<u8>,
    block: Vec<u8>,
    block_at: usize,
    position: u64,
    data_left: u64,
}

fn damaged(reason: &str) -> ReadError {
    ReadError::Damaged(format!("it is not a valid cabinet: {reason}"))
}

fn checksum(bytes: &[u8], seed: u32) -> u32 {
    let (chunks, tail) = bytes.as_chunks::<4>();
    let mut sum = seed;
    for chunk in chunks {
        sum ^= le32(chunk, 0);
    }
    let mut last = 0_u32;
    for (index, byte) in tail.iter().enumerate() {
        last |= u32::from(*byte) << (8 * (tail.len() - 1 - index));
    }
    sum ^ last
}

impl FolderStream {
    pub(super) fn open(
        mut file: BufReader<File>,
        start: u64,
        blocks: u16,
        method: Method,
        data_reserve: u8,
        data_left: u64,
    ) -> Result<Self, ReadError> {
        file.seek(SeekFrom::Start(start))?;
        Ok(Self {
            file,
            method,
            blocks_left: blocks,
            data_reserve,
            history: Vec::new(),
            packed: Vec::new(),
            window: Vec::new(),
            unpacked: Vec::new(),
            block: Vec::new(),
            block_at: 0,
            position: 0,
            data_left,
        })
    }

    pub(super) fn data_left(&self) -> u64 {
        self.data_left
    }

    pub(super) fn position(&self) -> u64 {
        self.position
    }

    pub(super) fn read(&mut self, buf: &mut [u8]) -> Result<usize, ReadError> {
        while self.block_at == self.block.len() {
            if !self.next_block()? {
                return Ok(0);
            }
        }
        let take = buf.len().min(self.block.len() - self.block_at);
        buf[..take].copy_from_slice(&self.block[self.block_at..self.block_at + take]);
        self.block_at += take;
        self.position += take as u64;
        Ok(take)
    }

    pub(super) fn skip(&mut self, mut bytes: u64) -> Result<(), ReadError> {
        let mut scratch = [0_u8; 4096];
        while bytes > 0 {
            let want = scratch
                .len()
                .min(usize::try_from(bytes).unwrap_or(usize::MAX));
            match self.read(&mut scratch[..want])? {
                0 => return Err(damaged("a file starts beyond the data its folder holds")),
                read => bytes -= read as u64,
            }
        }
        Ok(())
    }

    fn next_block(&mut self) -> Result<bool, ReadError> {
        if self.blocks_left == 0 {
            return Ok(false);
        }
        self.blocks_left -= 1;
        let mut header = [0_u8; DATA_HEADER_BYTES];
        self.file.read_exact(&mut header).map_err(stream_failure)?;
        self.file.seek_relative(i64::from(self.data_reserve))?;
        let packed_len = usize::from(le16(&header, 4));
        let unpacked_len = usize::from(le16(&header, 6));
        if unpacked_len > MAX_BLOCK_BYTES {
            return Err(damaged("a data block unpacks to more than 32,768 bytes"));
        }
        self.packed.clear();
        (&mut self.file)
            .take(u64::from(le16(&header, 4)).min(MAX_PACKED_BYTES))
            .read_to_end(&mut self.packed)
            .map_err(stream_failure)?;
        if self.packed.len() != packed_len {
            return Err(damaged("a data block is cut short"));
        }
        let used = (DATA_HEADER_BYTES + packed_len) as u64;
        #[cfg(test)]
        STEPS.with(|steps| steps.set(steps.get() + used));
        self.data_left = self
            .data_left
            .checked_sub(used)
            .ok_or_else(|| damaged("its folders hold more data than the file"))?;
        let stored_sum = le32(&header, 0);
        if stored_sum != 0 && checksum(&self.packed, checksum(&header[4..8], 0)) != stored_sum {
            return Err(damaged("a data block fails its checksum"));
        }
        self.block.clear();
        self.block_at = 0;
        match self.method {
            Method::Stored => {
                if packed_len != unpacked_len {
                    return Err(damaged(
                        "a stored data block's packed and unpacked sizes differ",
                    ));
                }
                self.block.extend_from_slice(&self.packed);
            }
            Method::Mszip => self.inflate(unpacked_len)?,
        }
        Ok(true)
    }

    fn inflate(&mut self, unpacked_len: usize) -> Result<(), ReadError> {
        let Some(body) = self.packed.strip_prefix(MSZIP_SIGNATURE) else {
            return Err(damaged("an MSZIP data block does not start with 'CK'"));
        };
        self.window.clear();
        if !self.history.is_empty() {
            let len = self.history.len() as u16;
            self.window.push(0);
            self.window.extend_from_slice(&len.to_le_bytes());
            self.window.extend_from_slice(&(!len).to_le_bytes());
            self.window.extend_from_slice(&self.history);
        }
        self.window.extend_from_slice(body);
        let prefix = self.history.len();
        self.unpacked.clear();
        self.unpacked
            .resize((prefix + unpacked_len + 1).min(MAX_UNPACKED_BYTES), 0);
        let mut inflater = Decompress::new(false);
        let status = inflater
            .decompress(&self.window, &mut self.unpacked, FlushDecompress::Finish)
            .map_err(|_| damaged("an MSZIP data block is not valid deflate data"))?;
        if status != Status::StreamEnd || inflater.total_out() as usize != prefix + unpacked_len {
            return Err(damaged(
                "an MSZIP data block does not unpack to the size it declares",
            ));
        }
        self.block
            .extend_from_slice(&self.unpacked[prefix..prefix + unpacked_len]);
        self.history.extend_from_slice(&self.block);
        let excess = self.history.len().saturating_sub(WINDOW_BYTES);
        self.history.drain(..excess);
        Ok(())
    }
}
