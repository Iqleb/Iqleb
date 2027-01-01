use std::fs::File;
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use super::guard::{ExpansionTrip, XZ_LZMA_MAX_DICTIONARY_BYTES, ZSTD_MAX_WINDOW_LOG};
use crate::{Detail, IqlebError, Ours};

const HEAD_BYTES: usize = 64;
const MIB: u64 = 1 << 20;
const XZ_MAGIC: [u8; 6] = [0xFD, b'7', b'z', b'X', b'Z', 0];
const ZSTD_MAGIC: [u8; 4] = [0x28, 0xB5, 0x2F, 0xFD];
const LZMA2_FILTER_ID: u64 = 0x21;
const ZSTD_WINDOW_TOO_LARGE_CODE: usize = 16;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Codec {
    Xz,
    Lzma,
    Zstd,
}

impl Codec {
    fn name(self) -> &'static str {
        match self {
            Codec::Xz => "xz",
            Codec::Lzma => "lzma",
            Codec::Zstd => "zstd",
        }
    }

    fn limit(self) -> u64 {
        match self {
            Codec::Xz | Codec::Lzma => XZ_LZMA_MAX_DICTIONARY_BYTES,
            Codec::Zstd => 1 << ZSTD_MAX_WINDOW_LOG,
        }
    }

    fn declared_in(self, head: &[u8]) -> Option<u64> {
        match self {
            Codec::Xz => xz_dictionary(head),
            Codec::Lzma => lzma_dictionary(head),
            Codec::Zstd => zstd_window(head),
        }
    }

    fn refuses(self, error: &io::Error) -> bool {
        match self {
            Codec::Xz | Codec::Lzma => matches!(
                error
                    .get_ref()
                    .and_then(|source| source.downcast_ref::<liblzma::stream::Error>()),
                Some(liblzma::stream::Error::MemLimit)
            ),
            Codec::Zstd => {
                error.to_string()
                    == zstd::zstd_safe::get_error_name(
                        0usize.wrapping_sub(ZSTD_WINDOW_TOO_LARGE_CODE),
                    )
            }
        }
    }
}

#[derive(Debug)]
pub(crate) struct DecoderLimit {
    path: String,
    codec: Codec,
    declared: Option<u64>,
}

impl DecoderLimit {
    fn read(path: &Path, codec: Codec) -> Self {
        let mut head = Vec::new();
        let _ =
            File::open(path).and_then(|file| file.take(HEAD_BYTES as u64).read_to_end(&mut head));
        Self {
            path: path.display().to_string(),
            codec,
            declared: codec
                .declared_in(&head)
                .filter(|&bytes| bytes > codec.limit()),
        }
    }

    pub(crate) fn to_error(&self) -> IqlebError {
        IqlebError::NeedsMemory {
            path: self.path.clone(),
            detail: Detail::ours(Ours::DecoderMemoryLimit {
                codec: self.codec.name(),
                declared: self.declared.map(mebibytes),
                limit: mebibytes(self.codec.limit()),
            }),
        }
    }
}

fn mebibytes(bytes: u64) -> String {
    if bytes.is_multiple_of(MIB) {
        format!("{} MiB", bytes / MIB)
    } else {
        format!("{:.1} MiB", bytes as f64 / MIB as f64)
    }
}

pub(super) struct Watched<R> {
    inner: R,
    codec: Codec,
    path: PathBuf,
    trip: ExpansionTrip,
}

impl<R> Watched<R> {
    pub(super) fn new(inner: R, codec: Codec, path: &Path, trip: &ExpansionTrip) -> Self {
        Self {
            inner,
            codec,
            path: path.to_path_buf(),
            trip: trip.clone(),
        }
    }
}

impl<R: Read> Read for Watched<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.inner.read(buf).inspect_err(|error| {
            if self.codec.refuses(error) {
                self.trip
                    .record_decoder(DecoderLimit::read(&self.path, self.codec));
            }
        })
    }
}

fn varint(bytes: &[u8], at: &mut usize) -> Option<u64> {
    let mut value = 0u64;
    for shift in (0..63).step_by(7) {
        let byte = *bytes.get(*at)?;
        *at += 1;
        value |= u64::from(byte & 0x7F) << shift;
        if byte & 0x80 == 0 {
            return Some(value);
        }
    }
    None
}

pub(crate) fn xz_dictionary(head: &[u8]) -> Option<u64> {
    let block = head.strip_prefix(&XZ_MAGIC)?.get(6..)?;
    let size = (usize::from(*block.first()?) + 1) * 4;
    let block = block.get(..size.checked_sub(4)?)?;
    let flags = *block.get(1)?;
    let mut at = 2;
    for present in [flags & 0x40, flags & 0x80] {
        if present != 0 {
            varint(block, &mut at)?;
        }
    }
    for _ in 0..=(flags & 3) {
        let id = varint(block, &mut at)?;
        let length = usize::try_from(varint(block, &mut at)?).ok()?;
        let properties = block.get(at..at.checked_add(length)?)?;
        if id == LZMA2_FILTER_ID {
            return match properties {
                [40] => Some(u64::from(u32::MAX)),
                [property @ 0..40] => Some((2 | u64::from(property & 1)) << (property / 2 + 11)),
                _ => None,
            };
        }
        at += length;
    }
    None
}

fn lzma_dictionary(head: &[u8]) -> Option<u64> {
    let (&properties, rest) = head.split_first()?;
    let dictionary: [u8; 4] = rest.get(..4)?.try_into().ok()?;
    (properties < 225).then(|| u64::from(u32::from_le_bytes(dictionary)))
}

pub(crate) fn zstd_window(head: &[u8]) -> Option<u64> {
    let frame = head.strip_prefix(&ZSTD_MAGIC)?;
    let descriptor = *frame.first()?;
    if descriptor & 0x20 == 0 {
        let window = *frame.get(1)?;
        let base = 1u64 << (10 + (window >> 3));
        return Some(base + base / 8 * u64::from(window & 7));
    }
    let at = 1 + [0, 1, 2, 4][usize::from(descriptor & 3)];
    let (length, bias) = [(1, 0), (2, 256), (4, 0), (8, 0)][usize::from(descriptor >> 6)];
    let size = frame.get(at..at + length)?;
    let mut bytes = [0u8; 8];
    bytes[..length].copy_from_slice(size);
    Some(u64::from_le_bytes(bytes) + bias)
}

#[cfg(test)]
mod tests;
