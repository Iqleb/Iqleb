use std::io::{Error, Read, Result};

use super::MAX_JSON_RECORD_BYTES;

const READ_BYTES: usize = 256 * 1024;
const BLOCK_CAPACITY: usize = 6 * READ_BYTES;

pub(crate) struct Blocks<R> {
    reader: R,
    held: Vec<u8>,
    start: usize,
    max_rows: usize,
    max_bytes: usize,
    spare_bytes: usize,
    last_end: fn(&[u8]) -> Option<usize>,
    ended: bool,
}

const LONGEST_END: usize = 4;

pub(crate) fn last_line_end(text: &[u8]) -> Option<usize> {
    memchr::memrchr(b'\n', text).map(|at| at + 1)
}

pub(crate) fn last_member_end(text: &[u8]) -> Option<usize> {
    memchr::memrchr_iter(b'\n', text)
        .find(|&at| {
            let line = &text[..at];
            line.strip_suffix(b"\r").unwrap_or(line).ends_with(b"},")
        })
        .map(|at| at + 1)
        .or_else(|| memchr::memmem::rfind(text, b"},{").map(|at| at + 2))
}

impl<R: Read> Blocks<R> {
    pub(crate) fn of_rows(reader: R, max_rows: usize, max_bytes: usize) -> Self {
        Self {
            reader,
            held: Vec::new(),
            start: 0,
            max_rows: max_rows.max(1),
            max_bytes,
            spare_bytes: MAX_JSON_RECORD_BYTES,
            last_end: last_line_end,
            ended: false,
        }
    }

    pub(crate) fn of_lines(reader: R, max_bytes: usize) -> Self {
        Self::of_rows(reader, usize::MAX, max_bytes)
    }

    pub(crate) fn of_members(reader: R, max_bytes: usize, spare_bytes: usize) -> Self {
        Self {
            spare_bytes,
            last_end: last_member_end,
            ..Self::of_lines(reader, max_bytes)
        }
    }

    pub(crate) fn next(&mut self) -> Result<Option<Vec<u8>>> {
        let block = self.read_block();
        if block.is_err() {
            self.held.clear();
            self.start = 0;
            self.ended = true;
        }
        block
    }

    fn read_block(&mut self) -> Result<Option<Vec<u8>>> {
        let (mut searched, mut rows) = (self.start, 0);
        loop {
            if self.max_rows == usize::MAX {
                if self.held.len() - self.start >= self.max_bytes {
                    let from = searched.saturating_sub(LONGEST_END).max(self.start);
                    if let Some(end) = (self.last_end)(&self.held[from..]) {
                        return Ok(Some(self.cut(from + end)));
                    }
                    searched = self.held.len();
                }
            } else {
                for offset in memchr::memchr_iter(b'\n', &self.held[searched..]) {
                    rows += 1;
                    let end = searched + offset + 1;
                    if rows == self.max_rows || end - self.start > self.max_bytes {
                        return Ok(Some(self.cut(end)));
                    }
                }
                searched = self.held.len();
            }
            if self.ended {
                let end = self.held.len();
                return Ok((end > self.start).then(|| self.cut(end)));
            }
            if self.held.len() - self.start > self.max_bytes.saturating_add(self.spare_bytes) {
                return Err(Error::other("a record is longer than a block may be"));
            }
            self.held.drain(..self.start);
            searched -= self.start;
            self.start = 0;
            let read = (&mut self.reader)
                .take(READ_BYTES as u64)
                .read_to_end(&mut self.held)?;
            self.ended = read == 0;
        }
    }

    fn cut(&mut self, end: usize) -> Vec<u8> {
        let kept = self.held.len() - end;
        if self.start > 0 || kept > end / 2 {
            let block = self.held[self.start..end].to_vec();
            self.start = end;
            return block;
        }
        let mut rest = Vec::with_capacity(BLOCK_CAPACITY);
        rest.extend_from_slice(&self.held[end..]);
        self.held.truncate(end);
        std::mem::replace(&mut self.held, rest)
    }
}

#[cfg(test)]
mod tests;
