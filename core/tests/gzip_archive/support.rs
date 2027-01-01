pub use crate::common::dirs::names;
use crate::common::options::options_for;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use flate2::read::MultiGzDecoder;
use flate2::write::GzEncoder;
use iqleb_core::archive::{detect, open_reader, EntryReader};
use iqleb_core::{convert, ConvertReport, IqlebError, OutputFormat};

pub const MTIME: u32 = 1_600_000_000;

pub fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("gzip")
        .join(name)
}

pub fn staged(dir: &Path, fixture_name: &str, name: &str) -> PathBuf {
    let path = dir.join(name);
    std::fs::copy(fixture(fixture_name), &path).unwrap();
    path
}

pub fn run(input: &Path, output: &Path, to: OutputFormat) -> Result<ConvertReport, IqlebError> {
    let options = options_for(to);
    convert(input, output, &options, |_| {})
}

pub fn gunzip(path: &Path) -> Vec<u8> {
    let mut body = Vec::new();
    MultiGzDecoder::new(std::fs::File::open(path).unwrap())
        .read_to_end(&mut body)
        .unwrap();
    body
}

pub fn gzip(body: &[u8]) -> Vec<u8> {
    let mut encoder = GzEncoder::new(Vec::new(), flate2::Compression::default());
    encoder.write_all(body).unwrap();
    encoder.finish().unwrap()
}

pub fn gzip_named(name: &[u8], mtime: u32, body: &[u8]) -> Vec<u8> {
    let mut encoder = flate2::GzBuilder::new()
        .filename(name)
        .mtime(mtime)
        .write(Vec::new(), flate2::Compression::default());
    encoder.write_all(body).unwrap();
    encoder.finish().unwrap()
}

#[derive(Debug, PartialEq, Eq)]
pub struct Header {
    pub name: Option<Vec<u8>>,
    pub mtime: u32,
}

pub fn header(path: &Path) -> Header {
    let bytes = std::fs::read(path).unwrap();
    assert_eq!(bytes[..2], [0x1f, 0x8b]);
    let name = (bytes[3] & 8 != 0).then(|| {
        let end = bytes[10..].iter().position(|byte| *byte == 0).unwrap();
        bytes[10..10 + end].to_vec()
    });
    Header {
        name,
        mtime: u32::from_le_bytes(bytes[4..8].try_into().unwrap()),
    }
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
