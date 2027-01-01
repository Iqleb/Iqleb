use std::io::{Read, Write};
use std::path::{Path, PathBuf};

pub use crate::common::dirs::names;
use crate::common::error_fields::field;
use crate::common::xz_fixture;
use iqleb_core::archive::{detect, open_reader, EntryReader};
use iqleb_core::{convert, ConvertOptions, ConvertReport, IqlebError, OutputFormat};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Codec {
    Zstd,
    Xz,
    Bzip2,
    Lz4,
}

pub const CODECS: [Codec; 4] = [Codec::Zstd, Codec::Xz, Codec::Bzip2, Codec::Lz4];

impl Codec {
    pub fn extension(self) -> &'static str {
        match self {
            Self::Zstd => "zst",
            Self::Xz => "xz",
            Self::Bzip2 => "bz2",
            Self::Lz4 => "lz4",
        }
    }

    pub fn output(self) -> OutputFormat {
        match self {
            Self::Zstd => OutputFormat::Zst,
            Self::Xz => OutputFormat::Xz,
            Self::Bzip2 => OutputFormat::Bz2,
            Self::Lz4 => OutputFormat::Lz4,
        }
    }

    pub fn fixture(self) -> String {
        format!("data.csv.{}", self.extension())
    }

    pub fn joined_fixture(self) -> &'static str {
        match self {
            Self::Zstd => "two-frames.zst",
            Self::Xz => "two-streams.xz",
            Self::Bzip2 => "two-streams.bz2",
            Self::Lz4 => "two-frames.lz4",
        }
    }

    pub fn decode(self, bytes: &[u8]) -> Vec<u8> {
        let mut body = Vec::new();
        match self {
            Self::Zstd => zstd::stream::copy_decode(bytes, &mut body).unwrap(),
            Self::Xz => {
                liblzma::read::XzDecoder::new_multi_decoder(bytes)
                    .read_to_end(&mut body)
                    .unwrap();
            }
            Self::Bzip2 => {
                bzip2::read::MultiBzDecoder::new(bytes)
                    .read_to_end(&mut body)
                    .unwrap();
            }
            Self::Lz4 => {
                lz4_flex::frame::FrameDecoder::new(bytes)
                    .read_to_end(&mut body)
                    .unwrap();
            }
        }
        body
    }

    pub fn encode(self, body: &[u8]) -> Vec<u8> {
        match self {
            Self::Zstd => zstd::stream::encode_all(body, 3).unwrap(),
            Self::Xz => xz_fixture::xz(body),
            Self::Bzip2 => {
                let mut encoder =
                    bzip2::write::BzEncoder::new(Vec::new(), bzip2::Compression::new(9));
                encoder.write_all(body).unwrap();
                encoder.finish().unwrap()
            }
            Self::Lz4 => {
                let mut encoder = lz4_flex::frame::FrameEncoder::new(Vec::new());
                encoder.write_all(body).unwrap();
                encoder.finish().unwrap()
            }
        }
    }
}

pub fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("codecs")
        .join(name)
}

pub fn source(name: &str) -> Vec<u8> {
    std::fs::read(fixture(name)).unwrap()
}

pub fn staged(dir: &Path, fixture_name: &str, name: &str) -> PathBuf {
    let path = dir.join(name);
    std::fs::copy(fixture(fixture_name), &path).unwrap();
    path
}

pub fn run(input: &Path, output: &Path, to: OutputFormat) -> Result<ConvertReport, IqlebError> {
    run_at(input, output, to, None)
}

pub fn run_at(
    input: &Path,
    output: &Path,
    to: OutputFormat,
    level: Option<u32>,
) -> Result<ConvertReport, IqlebError> {
    let options = ConvertOptions {
        to,
        archive_level: level,
        ..ConvertOptions::default()
    };
    convert(input, output, &options, |_| {})
}

pub fn entries(path: &Path) -> Vec<(String, Vec<u8>)> {
    let format = detect(path).unwrap().expect("an archive");
    let mut reader = open_reader(format, path).unwrap();
    let mut listed = Vec::new();
    while let Some(entry) = reader.next_entry().unwrap() {
        let mut body = Vec::new();
        let mut buf = vec![0_u8; 4096];
        while entry.has_body() {
            let read = reader.read_body(&mut buf).unwrap();
            if read == 0 {
                break;
            }
            body.extend_from_slice(&buf[..read]);
        }
        listed.push((String::from_utf8_lossy(&entry.name).into_owned(), body));
    }
    listed
}

pub fn refusal(error: &IqlebError) -> String {
    assert_eq!(error.kind(), "archive-refused", "{error}");
    field(error, "refusal").unwrap()
}
