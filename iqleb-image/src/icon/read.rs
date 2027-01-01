use std::fs::File;
use std::io::{self, BufReader, Cursor, Read, Seek, SeekFrom};
use std::path::Path;

use super::{
    ICNS_PNG_TYPES, MAX_ICON_ENTRIES, MAX_ICON_ENTRY_BYTES, MAX_ICON_FILE_BYTES, PNG_SIGNATURE,
};
use crate::guard::{human_bytes, SeekableInput};
use crate::{DecodeFormat, DecodedImage, ImageError, ImageMemoryDetail};

const LEGACY_TYPES: [([u8; 4], u32, [u8; 4], u64); 4] = [
    (*b"is32", 16, *b"s8mk", 0),
    (*b"il32", 32, *b"l8mk", 0),
    (*b"ih32", 48, *b"h8mk", 0),
    (*b"it32", 128, *b"t8mk", 4),
];

#[derive(Debug, Clone, Copy)]
pub(super) enum Kind {
    Embedded,
    Legacy {
        mask: Option<(u64, u64)>,
        skip: usize,
    },
    Unsupported(&'static str),
}

#[derive(Debug, Clone, Copy)]
pub(super) struct Entry {
    pub offset: u64,
    pub len: u64,
    pub side: u32,
    pub tag: [u8; 4],
    pub kind: Kind,
}

impl Entry {
    pub fn label(&self) -> String {
        if self.tag == [0; 4] {
            "embedded".to_string()
        } else {
            String::from_utf8_lossy(&self.tag).into_owned()
        }
    }
}

pub(super) struct Opened<'a> {
    file: Box<dyn SeekableInput + 'a>,
    len: u64,
    memory: bool,
    pub path: String,
    pub format: DecodeFormat,
}

fn array<const N: usize>(file: &mut impl Read) -> io::Result<[u8; N]> {
    let mut bytes = [0u8; N];
    file.read_exact(&mut bytes)?;
    Ok(bytes)
}

fn be(bytes: [u8; 4]) -> u64 {
    u64::from(u32::from_be_bytes(bytes))
}

fn le(bytes: [u8; 4]) -> u64 {
    u64::from(u32::from_le_bytes(bytes))
}

impl<'a> Opened<'a> {
    pub fn open(path: &Path, format: DecodeFormat) -> Result<Opened<'static>, ImageError> {
        let display = path.display().to_string();
        let read_failed = |source| ImageError::Read {
            path: display.clone(),
            source,
        };
        let file = File::open(path).map_err(read_failed)?;
        let len = file.metadata().map_err(read_failed)?.len();
        Opened::checked(Opened {
            file: Box::new(BufReader::new(file)),
            len,
            memory: false,
            path: display.clone(),
            format,
        })
    }

    pub fn memory(bytes: &'a [u8], format: DecodeFormat) -> Result<Self, ImageError> {
        Opened::checked(Opened {
            file: Box::new(Cursor::new(bytes)),
            len: bytes.len() as u64,
            memory: true,
            path: "<input>".to_string(),
            format,
        })
    }

    fn checked(opened: Self) -> Result<Self, ImageError> {
        let len = opened.len;
        if len > MAX_ICON_FILE_BYTES {
            return Err(opened.limit(format!(
                "it is {}, above the {} icon file limit",
                human_bytes(len),
                human_bytes(MAX_ICON_FILE_BYTES)
            )));
        }
        Ok(opened)
    }

    pub fn invalid(&self, source: image::ImageError) -> ImageError {
        if self.memory {
            return ImageError::InvalidImageData {
                format: self.format.extension(),
                source,
            };
        }
        crate::invalid_image(&self.path, self.format, source)
    }

    pub fn damaged(&self, message: impl Into<String>) -> ImageError {
        self.invalid(crate::authored(self.format.hint(), message))
    }

    fn truncated(&self) -> ImageError {
        self.invalid(image::ImageError::IoError(
            io::ErrorKind::UnexpectedEof.into(),
        ))
    }

    fn io(&self, error: io::Error) -> ImageError {
        if error.kind() == io::ErrorKind::UnexpectedEof {
            return self.truncated();
        }
        ImageError::Read {
            path: self.path.clone(),
            source: error,
        }
    }

    pub fn limit(&self, message: String) -> ImageError {
        ImageError::NeedsMemory {
            path: self.path.clone(),
            detail: ImageMemoryDetail::DecoderLimits {
                max_dimension: crate::MAX_IMAGE_DIMENSION.to_string(),
                max_alloc: human_bytes(crate::MAX_DECODE_ALLOC_BYTES),
                message,
            },
        }
    }

    fn too_many(&self) -> ImageError {
        self.limit(format!(
            "it holds more than {MAX_ICON_ENTRIES} images or sections, the most Iqleb reads"
        ))
    }

    pub fn bytes(&mut self, offset: u64, len: u64) -> Result<Vec<u8>, ImageError> {
        if len > MAX_ICON_ENTRY_BYTES {
            return Err(self.limit(format!(
                "one of its images is {}, above the {} per-image limit",
                human_bytes(len),
                human_bytes(MAX_ICON_ENTRY_BYTES)
            )));
        }
        self.file
            .seek(SeekFrom::Start(offset))
            .map_err(|error| self.io(error))?;
        let mut bytes = Vec::new();
        (&mut *self.file)
            .take(len.min(MAX_ICON_ENTRY_BYTES))
            .read_to_end(&mut bytes)
            .map_err(|error| self.io(error))?;
        if bytes.len() as u64 != len {
            return Err(self.truncated());
        }
        Ok(bytes)
    }

    pub fn decode_png(&self, bytes: &[u8]) -> Result<DecodedImage, ImageError> {
        crate::decode_from_memory(bytes).map_err(|error| match error {
            ImageError::InvalidImageData { source, .. } => self.invalid(source),
            ImageError::NeedsMemory { detail, .. } => ImageError::NeedsMemory {
                path: self.path.clone(),
                detail,
            },
            other => other,
        })
    }

    pub fn entries(&mut self) -> Result<Vec<Entry>, ImageError> {
        self.file.rewind().map_err(|error| self.io(error))?;
        match self.format {
            DecodeFormat::Ico => self.ico_entries(),
            _ => self.icns_entries(),
        }
    }

    fn ico_entries(&mut self) -> Result<Vec<Entry>, ImageError> {
        let head: [u8; 6] = array(&mut self.file).map_err(|error| self.io(error))?;
        if head[..4] != [0, 0, 1, 0] {
            return Err(self.damaged("it doesn't start with an ICO header"));
        }
        let count = usize::from(u16::from_le_bytes([head[4], head[5]]));
        if count == 0 {
            return Err(self.damaged("it holds no images"));
        }
        if count > MAX_ICON_ENTRIES {
            return Err(self.too_many());
        }
        let directory_end = 6 + 16 * count as u64;
        let mut entries = Vec::new();
        for number in 1..=count {
            let item: [u8; 16] = array(&mut self.file).map_err(|error| self.io(error))?;
            let len = le([item[8], item[9], item[10], item[11]]);
            let offset = le([item[12], item[13], item[14], item[15]]);
            if len == 0 || offset < directory_end || offset + len > self.len {
                return Err(
                    self.damaged(format!("image {number} lies outside the file or is empty"))
                );
            }
            entries.push(Entry {
                offset,
                len,
                side: 0,
                tag: [0; 4],
                kind: Kind::Embedded,
            });
        }
        Ok(entries)
    }

    fn icns_entries(&mut self) -> Result<Vec<Entry>, ImageError> {
        let head: [u8; 8] = array(&mut self.file).map_err(|error| self.io(error))?;
        if head[..4] != *b"icns" {
            return Err(self.damaged("it doesn't start with an ICNS header"));
        }
        let total = be([head[4], head[5], head[6], head[7]]);
        if total < 8 {
            return Err(self.damaged("its declared length is shorter than its header"));
        }
        if total > self.len {
            return Err(self.truncated());
        }
        let mut chunks: Vec<([u8; 4], u64, u64)> = Vec::new();
        let mut at = 8u64;
        while at + 8 <= total {
            self.file
                .seek(SeekFrom::Start(at))
                .map_err(|error| self.io(error))?;
            let item: [u8; 8] = array(&mut self.file).map_err(|error| self.io(error))?;
            let len = be([item[4], item[5], item[6], item[7]]);
            if len < 8 || at + len > total {
                return Err(self.damaged(format!(
                    "the {} section has a length that runs past the end of the file",
                    String::from_utf8_lossy(&item[..4])
                )));
            }
            chunks.push(([item[0], item[1], item[2], item[3]], at + 8, len - 8));
            if chunks.len() > MAX_ICON_ENTRIES {
                return Err(self.too_many());
            }
            at += len;
        }
        let mut entries = Vec::new();
        for &(tag, offset, len) in &chunks {
            let entry = |side, kind| Entry {
                offset,
                len,
                side,
                tag,
                kind,
            };
            if let Some(&(_, side)) = ICNS_PNG_TYPES.iter().find(|(known, _)| *known == tag) {
                entries.push(entry(side, Kind::Embedded));
            } else if tag == *b"ic04" || tag == *b"ic05" {
                let side = if tag == *b"ic04" { 16 } else { 32 };
                entries.push(entry(side, Kind::Unsupported("ARGB compression")));
            } else if let Some(&(_, side, mask_tag, skip)) =
                LEGACY_TYPES.iter().find(|(known, ..)| *known == tag)
            {
                let mask = chunks
                    .iter()
                    .find(|(candidate, ..)| *candidate == mask_tag)
                    .map(|&(_, mask_offset, mask_len)| (mask_offset, mask_len));
                entries.push(entry(
                    side,
                    Kind::Legacy {
                        mask,
                        skip: skip as usize,
                    },
                ));
            }
        }
        if entries.is_empty() {
            return Err(self.damaged("it holds no image Iqleb reads"));
        }
        Ok(entries)
    }

    pub fn dimensions(&mut self, entry: &Entry) -> Result<(u32, u32), ImageError> {
        let square = (entry.side, entry.side);
        if !matches!(entry.kind, Kind::Embedded) {
            return Ok(square);
        }
        let head = self.bytes(entry.offset, entry.len.min(32))?;
        let be32 = |at: usize| {
            head.get(at..at + 4)
                .map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
        };
        let le32 = |at: usize| {
            head.get(at..at + 4)
                .map(|b| i32::from_le_bytes([b[0], b[1], b[2], b[3]]))
        };
        if head.starts_with(&PNG_SIGNATURE) {
            return be32(16).zip(be32(20)).ok_or_else(|| self.truncated());
        }
        if self.format == DecodeFormat::Ico {
            let (width, height) = le32(4).zip(le32(8)).ok_or_else(|| self.truncated())?;
            return Ok((width.unsigned_abs(), height.unsigned_abs() / 2));
        }
        Ok(square)
    }
}
