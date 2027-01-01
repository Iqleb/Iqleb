use std::io::{Read, Seek, SeekFrom};

use super::error::CodecError;
use super::pcm::CENTRE_FOUR_MASK;

pub(super) const MAX_CHUNKS: usize = 65_536;
pub(super) const MAX_TEXT_CHUNK: u64 = 8 << 20;
const TEXT_CAP: usize = 8 << 20;
const USE_CHANNEL_BITMAP: u32 = 0x1_0000;
const BACK_CENTRE_FOUR_TAG: u32 = 0x0073_0004;

pub(super) fn damaged(message: impl Into<String>) -> CodecError {
    CodecError::Damaged(message.into())
}

pub(super) fn unsupported(message: impl Into<String>) -> CodecError {
    CodecError::Unsupported(message.into())
}

pub(super) fn channel_bitmap(body: &[u8]) -> Option<u32> {
    let mut fields = Bytes::new(body);
    match fields.u32_be().ok()? {
        USE_CHANNEL_BITMAP => fields.u32_be().ok(),
        BACK_CENTRE_FOUR_TAG => Some(CENTRE_FOUR_MASK),
        _ => None,
    }
}

pub(super) struct Bytes<'a>(&'a [u8]);

impl<'a> Bytes<'a> {
    pub fn new(data: &'a [u8]) -> Self {
        Self(data)
    }

    pub fn left(&self) -> usize {
        self.0.len()
    }

    pub fn take(&mut self, count: usize) -> Result<&'a [u8], CodecError> {
        if self.0.len() < count {
            return Err(damaged("a header ends before its declared length"));
        }
        let (head, tail) = self.0.split_at(count);
        self.0 = tail;
        Ok(head)
    }

    pub fn array<const N: usize>(&mut self) -> Result<[u8; N], CodecError> {
        let mut out = [0; N];
        out.copy_from_slice(self.take(N)?);
        Ok(out)
    }

    pub fn u16_le(&mut self) -> Result<u16, CodecError> {
        Ok(u16::from_le_bytes(self.array()?))
    }

    pub fn u32_le(&mut self) -> Result<u32, CodecError> {
        Ok(u32::from_le_bytes(self.array()?))
    }

    pub fn u64_le(&mut self) -> Result<u64, CodecError> {
        Ok(u64::from_le_bytes(self.array()?))
    }

    pub fn u16_be(&mut self) -> Result<u16, CodecError> {
        Ok(u16::from_be_bytes(self.array()?))
    }

    pub fn u32_be(&mut self) -> Result<u32, CodecError> {
        Ok(u32::from_be_bytes(self.array()?))
    }

    pub fn u64_be(&mut self) -> Result<u64, CodecError> {
        Ok(u64::from_be_bytes(self.array()?))
    }
}

#[derive(Debug, Clone, Copy)]
pub(super) struct Chunk {
    pub id: [u8; 4],
    pub start: u64,
    pub size: u64,
}

impl Chunk {
    pub fn end(&self) -> u64 {
        self.start.saturating_add(self.size)
    }

    pub fn next(&self) -> u64 {
        self.end().saturating_add(self.size & 1)
    }
}

pub(super) fn read_chunk<R: Read + Seek>(
    file: &mut R,
    at: u64,
    len: u64,
    big_endian: bool,
) -> Result<Option<Chunk>, CodecError> {
    let start = at.saturating_add(8);
    if start > len {
        return Ok(None);
    }
    file.seek(SeekFrom::Start(at))?;
    let mut header = [0; 8];
    file.read_exact(&mut header)?;
    let mut fields = Bytes::new(&header);
    let id = fields.array()?;
    let size = if big_endian {
        fields.u32_be()?
    } else {
        fields.u32_le()?
    };
    Ok(Some(Chunk {
        id,
        start,
        size: size.into(),
    }))
}

pub(super) fn read_small<R: Read + Seek>(
    file: &mut R,
    chunk: &Chunk,
    len: u64,
) -> Result<Option<Vec<u8>>, CodecError> {
    if chunk.end() > len || chunk.size > MAX_TEXT_CHUNK {
        return Ok(None);
    }
    file.seek(SeekFrom::Start(chunk.start))?;
    let mut body = vec![0; (chunk.size as usize).min(TEXT_CAP)];
    file.read_exact(&mut body)?;
    Ok(Some(body))
}

pub(super) fn text(bytes: &[u8]) -> Option<String> {
    let end = bytes.iter().position(|b| *b == 0).unwrap_or(bytes.len());
    let bytes = &bytes[..end];
    let decoded = match std::str::from_utf8(bytes) {
        Ok(text) => text.to_string(),
        Err(_) => bytes.iter().map(|b| char::from(*b)).collect(),
    };
    let trimmed = decoded.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_string())
}
