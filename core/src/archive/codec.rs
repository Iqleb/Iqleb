use std::fs::File;
use std::io::{self, BufRead, BufReader, ErrorKind, Read, Seek, SeekFrom, Write};
use std::path::Path;

use flate2::read::MultiGzDecoder;
use flate2::GzBuilder;

use super::error::{ReadError, Refusal};
use super::limits::ArchiveLimits;
use crate::convert::resources::memory_share;
use crate::document_security::expansion_ceiling;
use crate::read::decoder_limit::{xz_dictionary, zstd_window};

pub(super) const BUFFER_BYTES: usize = 64 * 1024;
const HEAD_BYTES: usize = 64;
const MIB: usize = 1 << 20;
const XZ_OVERHEAD_BYTES: usize = 2 * MIB;
const ZSTD_LOG_RANGE: (u32, u32) = (10, 31);
const MIN_FRAME_BYTES: usize = 7;
const SKIPPABLE_MASK: u32 = 0xFFFF_FFF0;
const SKIPPABLE_MAGIC: u32 = 0x184D_2A50;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Codec {
    Gzip,
    Zstd,
    Xz,
    Bzip2,
    Lz4,
}

fn skippable(head: &[u8]) -> bool {
    head.get(..4)
        .and_then(|magic| <[u8; 4]>::try_from(magic).ok())
        .is_some_and(|magic| u32::from_le_bytes(magic) & SKIPPABLE_MASK == SKIPPABLE_MAGIC)
}

fn floor_log2(value: usize) -> u32 {
    usize::BITS - 1 - value.max(1).leading_zeros()
}

impl Codec {
    pub fn name(self) -> &'static str {
        match self {
            Self::Gzip => "gzip",
            Self::Zstd => "zstd",
            Self::Xz => "xz",
            Self::Bzip2 => "bzip2",
            Self::Lz4 => "lz4",
        }
    }

    pub fn format(self) -> &'static str {
        match self {
            Self::Gzip => "GZIP",
            Self::Zstd => "ZSTD",
            Self::Xz => "XZ",
            Self::Bzip2 => "BZIP2",
            Self::Lz4 => "LZ4",
        }
    }

    pub(super) fn levels(self) -> Option<(u32, u32)> {
        match self {
            Self::Gzip | Self::Xz => Some((0, 9)),
            Self::Zstd => Some((1, 19)),
            Self::Bzip2 => Some((1, 9)),
            Self::Lz4 => None,
        }
    }

    pub(super) fn default_level(self) -> u32 {
        match self {
            Self::Gzip | Self::Xz => 6,
            Self::Zstd => 3,
            Self::Bzip2 => 9,
            Self::Lz4 => 0,
        }
    }

    pub(super) fn encoder_bytes(self, level: u32) -> usize {
        match self {
            Self::Gzip => 0,
            Self::Lz4 => 320 * 1024,
            Self::Bzip2 => 8 * MIB,
            Self::Zstd => match level {
                0..=9 => 16 * MIB,
                10..=15 => 48 * MIB,
                _ => 128 * MIB,
            },
            Self::Xz => [3, 9, 17, 32, 48, 94, 94, 186, 370, 674][level.min(9) as usize] * MIB,
        }
    }

    pub(super) fn starts(self, head: &[u8]) -> bool {
        match self {
            Self::Gzip => head.starts_with(&[0x1f, 0x8b]),
            Self::Zstd => head.starts_with(&[0x28, 0xB5, 0x2F, 0xFD]) || skippable(head),
            Self::Xz => head.starts_with(&[0xFD, b'7', b'z', b'X', b'Z', 0]),
            Self::Bzip2 => {
                head.starts_with(b"BZh")
                    && head
                        .get(3)
                        .is_some_and(|level| (b'1'..=b'9').contains(level))
            }
            Self::Lz4 => head.starts_with(&[0x04, 0x22, 0x4D, 0x18]) || skippable(head),
        }
    }

    pub(super) fn declared_memory(self, head: &[u8]) -> Option<u64> {
        match self {
            Self::Zstd => zstd_window(head),
            Self::Xz => xz_dictionary(head),
            Self::Gzip | Self::Bzip2 | Self::Lz4 => None,
        }
    }

    pub(super) fn failure(self, error: io::Error, budget: usize) -> ReadError {
        if let Some(refusal) = error
            .get_ref()
            .and_then(|inner| inner.downcast_ref::<Refusal>())
        {
            return ReadError::Refused(refusal.clone());
        }
        let reason = match error.kind() {
            ErrorKind::UnexpectedEof => "the data ends early, so the file is cut short".to_string(),
            ErrorKind::InvalidInput | ErrorKind::InvalidData | ErrorKind::Other => {
                let text = error.to_string();
                if text.contains("too much memory") || text.contains("memory usage limit") {
                    return ReadError::Unsupported(format!(
                        "a later part of the {} data needs a larger decoding window than the {} this run may use",
                        self.name(),
                        crate::read::guard::human_bytes(budget as u64)
                    ));
                }
                format!("its data is damaged ({text})")
            }
            _ => return ReadError::Io(error),
        };
        ReadError::Damaged(format!(
            "it is not a valid {} file: {reason}",
            self.format()
        ))
    }

    pub(super) fn open(
        self,
        path: &Path,
        limits: &ArchiveLimits,
        fixed_bytes: usize,
        capped: bool,
    ) -> Result<(Box<dyn Read>, usize), ReadError> {
        let mut head = Vec::new();
        File::open(path)?
            .take(HEAD_BYTES as u64)
            .read_to_end(&mut head)?;
        if !self.starts(&head) {
            return Err(ReadError::Damaged(format!(
                "it is not a valid {} file: it does not start with the {} signature",
                self.format(),
                self.name()
            )));
        }
        let budget = limits.memory_bytes.unwrap_or_else(memory_share);
        let allowed = budget.saturating_sub(fixed_bytes);
        let declared = self.declared_memory(&head).unwrap_or(match self {
            Self::Bzip2 => 4 * MIB as u64,
            Self::Lz4 => 8 * MIB as u64,
            _ => 0,
        });
        if declared > allowed as u64 {
            return Err(ReadError::Refused(Refusal::Memory {
                path: path.display().to_string(),
                bytes: usize::try_from(declared)
                    .unwrap_or(usize::MAX)
                    .saturating_add(fixed_bytes),
                budget,
            }));
        }
        let file = BufReader::with_capacity(BUFFER_BYTES, File::open(path)?);
        let decoder: Box<dyn Read> = match self {
            Self::Gzip => Box::new(MultiGzDecoder::new(file)),
            Self::Zstd => {
                let mut decoder = zstd::stream::read::Decoder::with_buffer(file)?;
                decoder.window_log_max(
                    floor_log2(allowed).clamp(ZSTD_LOG_RANGE.0, ZSTD_LOG_RANGE.1),
                )?;
                Box::new(decoder)
            }
            Self::Xz => {
                let stream = liblzma::stream::Stream::new_stream_decoder(
                    (allowed.saturating_sub(XZ_OVERHEAD_BYTES) as u64).max(1),
                    liblzma::stream::CONCATENATED,
                )
                .map_err(|error| io::Error::new(ErrorKind::InvalidData, error.to_string()))?;
                Box::new(liblzma::read::XzDecoder::new_stream(file, stream))
            }
            Self::Bzip2 => Box::new(bzip2::bufread::MultiBzDecoder::new(file)),
            Self::Lz4 => Box::new(Frames::new(file)),
        };
        let decoder: Box<dyn Read> = if capped {
            Box::new(Capped {
                inner: decoder,
                decoded: 0,
                ceiling: expansion_ceiling(std::fs::metadata(path)?.len(), limits.tar_stream_cap()),
                path: path.display().to_string(),
            })
        } else {
            decoder
        };
        Ok((decoder, declared as usize))
    }
}

struct Capped {
    inner: Box<dyn Read>,
    decoded: u64,
    ceiling: u64,
    path: String,
}

impl Read for Capped {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let read = self.inner.read(buf)?;
        self.decoded += read as u64;
        if self.decoded > self.ceiling {
            return Err(io::Error::new(
                ErrorKind::InvalidData,
                Refusal::TotalBytes {
                    path: self.path.clone(),
                    bytes: self.decoded,
                    limit: self.ceiling,
                },
            ));
        }
        Ok(read)
    }
}

struct EndWatch {
    inner: BufReader<File>,
    ended: bool,
}

impl Read for EndWatch {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let read = self.inner.read(buf)?;
        self.ended |= read == 0 && !buf.is_empty();
        Ok(read)
    }
}

impl BufRead for EndWatch {
    fn fill_buf(&mut self) -> io::Result<&[u8]> {
        self.inner.fill_buf()
    }

    fn consume(&mut self, amount: usize) {
        self.inner.consume(amount);
    }
}

impl Seek for EndWatch {
    fn seek(&mut self, position: SeekFrom) -> io::Result<u64> {
        self.inner.seek(position)
    }
}

struct Frames {
    decoder: lz4_flex::frame::FrameDecoder<EndWatch>,
    idle: bool,
}

impl Frames {
    fn new(file: BufReader<File>) -> Self {
        Self {
            decoder: lz4_flex::frame::FrameDecoder::new(EndWatch {
                inner: file,
                ended: false,
            }),
            idle: true,
        }
    }
}

impl Read for Frames {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        loop {
            if self.idle {
                let reader = self.decoder.get_mut();
                let at = reader.stream_position()?;
                reader.seek(SeekFrom::Start(at))?;
                match reader.fill_buf()?.len() {
                    0 => return Ok(0),
                    1..MIN_FRAME_BYTES => return Err(ErrorKind::UnexpectedEof.into()),
                    _ => self.idle = false,
                }
            }
            match self.decoder.read(buf) {
                Ok(0) if self.decoder.get_ref().ended => {
                    return Err(ErrorKind::UnexpectedEof.into())
                }
                Ok(0) => self.idle = true,
                Err(error) => {
                    let Some(lz4_flex::frame::Error::SkippableFrame(length)) = error
                        .get_ref()
                        .and_then(|inner| inner.downcast_ref::<lz4_flex::frame::Error>())
                    else {
                        return Err(error);
                    };
                    let length = u64::from(*length);
                    let reader = self.decoder.get_mut();
                    if io::copy(&mut reader.take(length), &mut io::sink())? < length {
                        return Err(ErrorKind::UnexpectedEof.into());
                    }
                    self.idle = true;
                }
                other => return other,
            }
        }
    }
}

pub(super) enum Encoder {
    Gzip(Box<flate2::write::GzEncoder<Vec<u8>>>),
    Zstd(Box<zstd::stream::write::Encoder<'static, Vec<u8>>>),
    Xz(Box<liblzma::write::XzEncoder<Vec<u8>>>),
    Bzip2(Box<bzip2::write::BzEncoder<Vec<u8>>>),
    Lz4(Box<lz4_flex::frame::FrameEncoder<Vec<u8>>>),
}

impl Encoder {
    pub(super) fn new(codec: Codec, level: u32) -> io::Result<Self> {
        Ok(match codec {
            Codec::Gzip => Self::Gzip(Box::new(
                GzBuilder::new()
                    .mtime(0)
                    .write(Vec::new(), flate2::Compression::new(level)),
            )),
            Codec::Zstd => {
                let mut encoder = zstd::stream::write::Encoder::new(Vec::new(), level as i32)?;
                encoder.include_checksum(true)?;
                Self::Zstd(Box::new(encoder))
            }
            Codec::Xz => Self::Xz(Box::new(liblzma::write::XzEncoder::new(Vec::new(), level))),
            Codec::Bzip2 => Self::Bzip2(Box::new(bzip2::write::BzEncoder::new(
                Vec::new(),
                bzip2::Compression::new(level),
            ))),
            Codec::Lz4 => Self::Lz4(Box::new(lz4_flex::frame::FrameEncoder::with_frame_info(
                lz4_flex::frame::FrameInfo::new().content_checksum(true),
                Vec::new(),
            ))),
        })
    }

    pub(super) fn emit(
        &mut self,
        sink: &mut dyn super::OutputSink,
        bytes: &[u8],
    ) -> io::Result<()> {
        match self {
            Self::Gzip(encoder) => encoder.write_all(bytes)?,
            Self::Zstd(encoder) => encoder.write_all(bytes)?,
            Self::Xz(encoder) => encoder.write_all(bytes)?,
            Self::Bzip2(encoder) => encoder.write_all(bytes)?,
            Self::Lz4(encoder) => encoder.write_all(bytes)?,
        }
        let pending = match self {
            Self::Gzip(encoder) => encoder.get_mut(),
            Self::Zstd(encoder) => encoder.get_mut(),
            Self::Xz(encoder) => encoder.get_mut(),
            Self::Bzip2(encoder) => encoder.get_mut(),
            Self::Lz4(encoder) => encoder.get_mut(),
        };
        sink.write_all(pending)?;
        pending.clear();
        Ok(())
    }

    pub(super) fn finish(self, sink: &mut dyn super::OutputSink) -> io::Result<()> {
        let tail = match self {
            Self::Gzip(encoder) => encoder.finish()?,
            Self::Zstd(encoder) => encoder.finish()?,
            Self::Xz(encoder) => encoder.finish()?,
            Self::Bzip2(encoder) => encoder.finish()?,
            Self::Lz4(encoder) => encoder.finish().map_err(io::Error::other)?,
        };
        sink.write_all(&tail)
    }
}
