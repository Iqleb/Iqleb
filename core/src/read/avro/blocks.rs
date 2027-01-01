use std::fmt;
use std::io::{self, Read};

pub(super) const MAX_EMPTY_BLOCK_BYTES: u64 = 64 * 1024 * 1024;
const ZSTD_MAGIC: u32 = 0xFD2F_B528;
const ZSTD_SKIPPABLE_MAGIC: u32 = 0x184D_2A50;

#[derive(Debug)]
pub(super) struct EmptyBlockWindow(pub(super) u64);

impl fmt::Display for EmptyBlockWindow {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "the Avro zero-record block declares a {} byte decoding window",
            self.0
        )
    }
}

impl std::error::Error for EmptyBlockWindow {}
const MAX_PENDING_BYTES: u64 = MAX_EMPTY_BLOCK_BYTES + 16;

#[derive(Clone, Copy, PartialEq)]
enum Codec {
    Null,
    Deflate,
    Snappy,
    Zstandard,
    Other,
}

enum Phase {
    Header,
    Blocks,
    Body(u64),
    Raw,
}

pub(super) struct SkipEmptyBlocks<R> {
    inner: R,
    phase: Phase,
    pending: Vec<u8>,
    position: usize,
    codec: Codec,
    sync: [u8; 16],
}

impl<R: Read> SkipEmptyBlocks<R> {
    pub(super) fn new(inner: R) -> Self {
        Self {
            inner,
            phase: Phase::Header,
            pending: Vec::new(),
            position: 0,
            codec: Codec::Null,
            sync: [0; 16],
        }
    }

    fn varint(&mut self) -> io::Result<Option<i64>> {
        let mut value = 0u64;
        for shift in (0..70).step_by(7) {
            let mut byte = [0u8];
            if self.inner.read(&mut byte)? == 0 {
                return if shift == 0 {
                    Ok(None)
                } else {
                    Err(io::ErrorKind::UnexpectedEof.into())
                };
            }
            if self.pending.len() as u64 >= MAX_PENDING_BYTES {
                return Err(io::ErrorKind::InvalidData.into());
            }
            self.pending.push(byte[0]);
            value |= u64::from(byte[0] & 0x7f) << shift;
            if byte[0] & 0x80 == 0 {
                return Ok(Some((value >> 1) as i64 ^ -((value & 1) as i64)));
            }
        }
        Err(io::ErrorKind::InvalidData.into())
    }

    fn block_varint(&mut self) -> io::Result<Option<i64>> {
        self.varint().map_err(|error| match error.kind() {
            io::ErrorKind::UnexpectedEof => io::ErrorKind::Other.into(),
            _ => error,
        })
    }

    fn length(&mut self) -> io::Result<u64> {
        match self.varint()? {
            Some(length) if (0..=MAX_EMPTY_BLOCK_BYTES as i64).contains(&length) => {
                Ok(length as u64)
            }
            _ => Err(io::ErrorKind::InvalidData.into()),
        }
    }

    fn take(&mut self, length: u64) -> io::Result<usize> {
        let start = self.pending.len();
        if start as u64 + length > MAX_PENDING_BYTES {
            return Err(io::ErrorKind::InvalidData.into());
        }
        (&mut self.inner)
            .take(length.min(MAX_PENDING_BYTES))
            .read_to_end(&mut self.pending)?;
        if (self.pending.len() - start) as u64 == length {
            Ok(start)
        } else {
            Err(io::ErrorKind::UnexpectedEof.into())
        }
    }

    fn parse_header(&mut self) -> io::Result<()> {
        let outcome = self.scan_header();
        match outcome {
            Ok(()) => self.phase = Phase::Blocks,
            Err(error)
                if matches!(
                    error.kind(),
                    io::ErrorKind::UnexpectedEof | io::ErrorKind::InvalidData
                ) =>
            {
                self.phase = Phase::Raw;
            }
            Err(error) => return Err(error),
        }
        Ok(())
    }

    fn scan_header(&mut self) -> io::Result<()> {
        let magic = self.take(4)?;
        if &self.pending[magic..] != b"Obj\x01" {
            return Err(io::ErrorKind::InvalidData.into());
        }
        loop {
            let Some(entries) = self.varint()? else {
                return Err(io::ErrorKind::UnexpectedEof.into());
            };
            if entries == 0 {
                break;
            }
            if entries < 0 {
                self.length()?;
            }
            for _ in 0..entries.unsigned_abs() {
                let key_length = self.length()?;
                let key = self.take(key_length)?;
                let key = self.pending[key..].to_vec();
                let value_length = self.length()?;
                let value = self.take(value_length)?;
                if key == b"avro.codec" {
                    self.codec = match &self.pending[value..] {
                        b"null" => Codec::Null,
                        b"deflate" => Codec::Deflate,
                        b"snappy" => Codec::Snappy,
                        b"zstandard" => Codec::Zstandard,
                        _ => Codec::Other,
                    };
                }
            }
        }
        let sync = self.take(16)?;
        self.sync.copy_from_slice(&self.pending[sync..]);
        Ok(())
    }

    fn next_block(&mut self) -> io::Result<()> {
        self.pending.clear();
        self.position = 0;
        let Some(count) = self.block_varint()? else {
            self.phase = Phase::Raw;
            return Ok(());
        };
        let size = self.block_varint()?.ok_or(io::ErrorKind::Other)?;
        if count != 0 || size < 0 {
            self.phase = match size {
                0.. if count > 0 => Phase::Body(size as u64 + 16),
                _ => Phase::Raw,
            };
            return Ok(());
        }
        self.skip_empty_block(size)
    }

    fn skip_empty_block(&mut self, size: i64) -> io::Result<()> {
        let corrupt = |detail: &str| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                format!("the Avro zero-record block {detail}"),
            )
        };
        if size as u64 > MAX_EMPTY_BLOCK_BYTES {
            return Err(corrupt("declares a payload past the safety limit"));
        }
        self.pending.clear();
        let payload = self
            .take(size as u64)
            .map_err(|_| corrupt("is truncated"))?;
        let marker = self.take(16).map_err(|_| corrupt("is truncated"))?;
        if self.pending[marker..] != self.sync {
            return Err(corrupt("is followed by a wrong sync marker"));
        }
        let empty = payload_decodes_empty(self.codec, &self.pending[payload..marker])
            .map_err(io::Error::other)?;
        if !empty {
            return Err(corrupt("holds a non-empty payload"));
        }
        self.pending.clear();
        Ok(())
    }
}

fn yields_nothing(decoded: impl Read) -> bool {
    let mut sink = Vec::new();
    decoded.take(1).read_to_end(&mut sink).is_ok() && sink.is_empty()
}

fn payload_decodes_empty(codec: Codec, payload: &[u8]) -> Result<bool, EmptyBlockWindow> {
    Ok(match codec {
        Codec::Null => payload.is_empty(),
        Codec::Deflate => yields_nothing(flate2::read::DeflateDecoder::new(payload)),
        Codec::Snappy => {
            payload.len() >= 4 && {
                let raw = &payload[..payload.len() - 4];
                snap::raw::decompress_len(raw).is_ok_and(|length| length == 0)
                    && snap::raw::Decoder::new()
                        .decompress_vec(raw)
                        .is_ok_and(|decoded| decoded.is_empty())
            }
        }
        Codec::Zstandard => {
            zstd_frames_are_empty(payload)? && zstd::Decoder::new(payload).is_ok_and(yields_nothing)
        }
        Codec::Other => true,
    })
}

fn zstd_frames_are_empty(payload: &[u8]) -> Result<bool, EmptyBlockWindow> {
    let mut rest = payload;
    while !rest.is_empty() {
        let Some(next) = zstd_frame_end(rest) else {
            return Ok(false);
        };
        rest = next?;
    }
    Ok(true)
}

fn zstd_frame_end(rest: &[u8]) -> Option<Result<&[u8], EmptyBlockWindow>> {
    let magic = u32::from_le_bytes(rest.get(..4)?.try_into().ok()?);
    if magic & 0xFFFF_FFF0 == ZSTD_SKIPPABLE_MAGIC {
        let size = u32::from_le_bytes(rest.get(4..8)?.try_into().ok()?) as usize;
        return Some(Ok(rest.get(8usize.checked_add(size)?..)?));
    }
    if magic != ZSTD_MAGIC {
        return None;
    }
    let descriptor = *rest.get(4)?;
    let single_segment = descriptor & 0x20 != 0;
    let mut at = 5;
    let window = if single_segment {
        0
    } else {
        let exponent = *rest.get(at)?;
        at += 1;
        let base = 1u64 << (10 + (exponent >> 3));
        base + base / 8 * u64::from(exponent & 7)
    };
    at += [0, 1, 2, 4][usize::from(descriptor & 3)];
    let content_flag = descriptor >> 6;
    if content_flag == 1 {
        return None;
    }
    let content_size = match content_flag {
        0 => usize::from(single_segment),
        2 => 4,
        _ => 8,
    };
    if rest
        .get(at..at + content_size)?
        .iter()
        .any(|byte| *byte != 0)
    {
        return None;
    }
    at += content_size;
    if window > MAX_EMPTY_BLOCK_BYTES {
        return Some(Err(EmptyBlockWindow(window)));
    }
    loop {
        let header = rest.get(at..at + 3)?;
        let header = u32::from(header[0]) | u32::from(header[1]) << 8 | u32::from(header[2]) << 16;
        at += 3 + match (header >> 1) & 3 {
            0 | 2 => (header >> 3) as usize,
            1 => 1,
            _ => return None,
        };
        if header & 1 == 1 {
            break;
        }
    }
    if descriptor & 0x04 != 0 {
        at += 4;
    }
    Some(Ok(rest.get(at..)?))
}

impl<R: Read> Read for SkipEmptyBlocks<R> {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        if out.is_empty() {
            return Ok(0);
        }
        loop {
            if self.position < self.pending.len() {
                let length = out.len().min(self.pending.len() - self.position);
                out[..length].copy_from_slice(&self.pending[self.position..][..length]);
                self.position += length;
                return Ok(length);
            }
            match self.phase {
                Phase::Raw => return self.inner.read(out),
                Phase::Header => self.parse_header()?,
                Phase::Blocks => self.next_block()?,
                Phase::Body(0) => self.phase = Phase::Blocks,
                Phase::Body(remaining) => {
                    let limit = out
                        .len()
                        .min(usize::try_from(remaining).unwrap_or(usize::MAX));
                    let length = self.inner.read(&mut out[..limit])?;
                    self.phase = Phase::Body(remaining - length as u64);
                    if length == 0 {
                        self.phase = Phase::Raw;
                    }
                    return Ok(length);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;
