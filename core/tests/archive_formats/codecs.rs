use std::io::Write;

use iqleb_core::archive::ArchiveFormat;
use lz4_flex::frame::{BlockMode, FrameEncoder, FrameInfo};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Codec {
    Zstd,
    Xz,
    Bzip2,
    Lz4,
}

pub const CODECS: [Codec; 4] = [Codec::Zstd, Codec::Xz, Codec::Bzip2, Codec::Lz4];
pub const TAR_CODECS: [Codec; 3] = [Codec::Zstd, Codec::Xz, Codec::Bzip2];

pub const SKIPPABLE_ZSTD: u32 = 0x184D_2A50;
pub const SKIPPABLE_LZ4: u32 = 0x184D_2A5F;

impl Codec {
    pub fn extension(self) -> &'static str {
        match self {
            Self::Zstd => "zst",
            Self::Xz => "xz",
            Self::Bzip2 => "bz2",
            Self::Lz4 => "lz4",
        }
    }

    pub fn tar_extension(self) -> Option<&'static str> {
        match self {
            Self::Zstd => Some("tar.zst"),
            Self::Xz => Some("tar.xz"),
            Self::Bzip2 => Some("tar.bz2"),
            Self::Lz4 => None,
        }
    }

    pub fn single(self) -> ArchiveFormat {
        match self {
            Self::Zstd => ArchiveFormat::Zstd,
            Self::Xz => ArchiveFormat::Xz,
            Self::Bzip2 => ArchiveFormat::Bzip2,
            Self::Lz4 => ArchiveFormat::Lz4,
        }
    }

    pub fn tarred(self) -> Option<ArchiveFormat> {
        match self {
            Self::Zstd => Some(ArchiveFormat::TarZst),
            Self::Xz => Some(ArchiveFormat::TarXz),
            Self::Bzip2 => Some(ArchiveFormat::TarBz2),
            Self::Lz4 => None,
        }
    }

    pub fn default_level(self) -> u32 {
        match self {
            Self::Zstd => 3,
            Self::Xz => 6,
            Self::Bzip2 => 9,
            Self::Lz4 => 0,
        }
    }

    pub fn signature(self) -> &'static [u8] {
        match self {
            Self::Zstd => &[0x28, 0xB5, 0x2F, 0xFD],
            Self::Xz => &[0xFD, b'7', b'z', b'X', b'Z', 0],
            Self::Bzip2 => b"BZh9",
            Self::Lz4 => &[0x04, 0x22, 0x4D, 0x18],
        }
    }

    pub fn encode(self, body: &[u8]) -> Vec<u8> {
        self.encode_at(self.default_level(), body)
    }

    pub fn encode_at(self, level: u32, body: &[u8]) -> Vec<u8> {
        match self {
            Self::Zstd => zstd_with(level as i32, true, body),
            Self::Xz => xz_with(level, liblzma::stream::Check::Crc64, body),
            Self::Bzip2 => {
                let mut encoder =
                    bzip2::write::BzEncoder::new(Vec::new(), bzip2::Compression::new(level));
                encoder.write_all(body).unwrap();
                encoder.finish().unwrap()
            }
            Self::Lz4 => lz4_with(FrameInfo::new(), body),
        }
    }

    pub fn joined(self, parts: &[&[u8]]) -> Vec<u8> {
        parts.iter().flat_map(|part| self.encode(part)).collect()
    }
}

pub fn zstd_with(level: i32, checksum: bool, body: &[u8]) -> Vec<u8> {
    let mut encoder = zstd::stream::write::Encoder::new(Vec::new(), level).unwrap();
    encoder.include_checksum(checksum).unwrap();
    encoder.write_all(body).unwrap();
    encoder.finish().unwrap()
}

pub fn xz_with(level: u32, check: liblzma::stream::Check, body: &[u8]) -> Vec<u8> {
    let stream = liblzma::stream::Stream::new_easy_encoder(level, check).unwrap();
    let mut encoder = liblzma::write::XzEncoder::new_stream(Vec::new(), stream);
    encoder.write_all(body).unwrap();
    encoder.finish().unwrap()
}

pub fn lz4_with(info: FrameInfo, body: &[u8]) -> Vec<u8> {
    let mut encoder = FrameEncoder::with_frame_info(info, Vec::new());
    encoder.write_all(body).unwrap();
    encoder.finish().unwrap()
}

pub fn lz4_independent_with_block_checksums(body: &[u8]) -> Vec<u8> {
    lz4_with(
        FrameInfo::new()
            .block_mode(BlockMode::Independent)
            .block_checksums(true),
        body,
    )
}

pub fn skippable(magic: u32, payload: &[u8]) -> Vec<u8> {
    let mut frame = magic.to_le_bytes().to_vec();
    frame.extend((payload.len() as u32).to_le_bytes());
    frame.extend_from_slice(payload);
    frame
}

pub fn archive_level(format: ArchiveFormat) -> Option<u32> {
    match format {
        ArchiveFormat::Tar | ArchiveFormat::Lz4 => None,
        _ => Some(1),
    }
}
