use std::io::{BufRead, Read};

pub(super) struct SurrogatePairs<R> {
    pub(super) inner: R,
    pending: Vec<u8>,
    ready: Vec<u8>,
    position: usize,
    direct: bool,
}

impl<R: BufRead> SurrogatePairs<R> {
    pub(super) fn new(inner: R) -> Self {
        Self {
            inner,
            pending: Vec::new(),
            ready: Vec::new(),
            position: 0,
            direct: false,
        }
    }

    fn translate(&mut self, at_end: bool) {
        let bytes = std::mem::take(&mut self.pending);
        let (mut at, mut copied) = (0, 0);
        while let Some(offset) = memchr::memchr(b'\\', &bytes[at..]) {
            let start = at + offset;
            let rest = &bytes[start..];
            if rest.len() < ESCAPED_PAIR_LEN && !at_end {
                self.ready.extend_from_slice(&bytes[copied..start]);
                self.pending = rest.to_vec();
                return;
            }
            match escaped_pair(rest) {
                Some(c) => {
                    self.ready.extend_from_slice(&bytes[copied..start]);
                    let mut utf8 = [0; 4];
                    self.ready
                        .extend_from_slice(c.encode_utf8(&mut utf8).as_bytes());
                    at = start + ESCAPED_PAIR_LEN;
                    copied = at;
                }
                None => at = (start + 2).min(bytes.len()),
            }
        }
        self.ready.extend_from_slice(&bytes[copied..]);
    }
}

impl<R: BufRead> Read for SurrogatePairs<R> {
    fn read(&mut self, out: &mut [u8]) -> std::io::Result<usize> {
        let available = self.fill_buf()?;
        let n = available.len().min(out.len());
        out[..n].copy_from_slice(&available[..n]);
        self.consume(n);
        Ok(n)
    }
}

impl<R: BufRead> BufRead for SurrogatePairs<R> {
    fn fill_buf(&mut self) -> std::io::Result<&[u8]> {
        if self.position == self.ready.len() && self.pending.is_empty() {
            let chunk = self.inner.fill_buf()?;
            if !chunk.is_empty() && memchr::memchr(b'\\', chunk).is_none() {
                self.direct = true;
                return self.inner.fill_buf();
            }
        }
        if self.position == self.ready.len() {
            self.ready.clear();
            self.position = 0;
            while self.ready.is_empty() {
                let chunk = self.inner.fill_buf()?;
                let at_end = chunk.is_empty();
                let taken = chunk.len();
                self.pending.extend_from_slice(chunk);
                self.inner.consume(taken);
                self.translate(at_end);
                if at_end {
                    break;
                }
            }
        }
        Ok(&self.ready[self.position..])
    }

    fn consume(&mut self, amount: usize) {
        if self.direct {
            self.direct = false;
            self.inner.consume(amount);
        } else {
            self.position += amount;
        }
    }
}

const ESCAPED_PAIR_LEN: usize = 12;

fn escaped_pair(bytes: &[u8]) -> Option<char> {
    if bytes.len() < ESCAPED_PAIR_LEN || &bytes[..2] != b"\\u" || &bytes[6..8] != b"\\u" {
        return None;
    }
    let high = hex4(&bytes[2..6])?;
    let low = hex4(&bytes[8..12])?;
    if !(0xD800..0xDC00).contains(&high) || !(0xDC00..0xE000).contains(&low) {
        return None;
    }
    char::from_u32(0x1_0000 + ((high - 0xD800) << 10) + (low - 0xDC00))
}

fn hex4(digits: &[u8]) -> Option<u32> {
    digits.iter().try_fold(0u32, |value, &digit| {
        Some(value << 4 | (digit as char).to_digit(16)?)
    })
}
