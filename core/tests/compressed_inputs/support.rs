use crate::common::options::options_for;
use crate::common::{write_file, xz_fixture};
use flate2::write::GzEncoder;
use flate2::Compression as GzLevel;
use std::io::Write;
use std::path::{Path, PathBuf};

pub(super) const CSV: &str = "id,name,score\n1,Amina,87.5\n2,Omar,63.25\n3,Sara,91.0\n";

pub(super) fn gzip(dir: &Path, name: &str, content: &[u8]) -> PathBuf {
    write_file(dir, name, gzip_bytes(content))
}

pub(super) fn zstd_file(dir: &Path, name: &str, content: &[u8]) -> PathBuf {
    write_file(dir, name, zstd_bytes(content))
}

pub(super) fn bzip2_file(dir: &Path, name: &str, content: &[u8]) -> PathBuf {
    write_file(dir, name, bzip2_bytes(content))
}

pub(super) fn xz_file(dir: &Path, name: &str, content: &[u8]) -> PathBuf {
    write_file(dir, name, xz_fixture::xz(content))
}

pub(super) fn lzma_file(dir: &Path, name: &str, content: &[u8]) -> PathBuf {
    write_file(dir, name, xz_fixture::lzma(content))
}

pub(super) fn gzip_bytes(content: &[u8]) -> Vec<u8> {
    let mut enc = GzEncoder::new(Vec::new(), GzLevel::default());
    enc.write_all(content).unwrap();
    enc.finish().unwrap()
}

pub(super) fn bzip2_bytes(content: &[u8]) -> Vec<u8> {
    let mut enc = bzip2::write::BzEncoder::new(Vec::new(), bzip2::Compression::default());
    enc.write_all(content).unwrap();
    enc.finish().unwrap()
}

pub(super) fn zstd_bytes(content: &[u8]) -> Vec<u8> {
    zstd::stream::encode_all(content, 0).unwrap()
}

pub(super) fn xz_bytes(content: &[u8]) -> Vec<u8> {
    let mut enc = liblzma::write::XzEncoder::new(Vec::new(), 6);
    enc.write_all(content).unwrap();
    enc.finish().unwrap()
}

pub(super) fn lzma_bytes(content: &[u8]) -> Vec<u8> {
    let options = liblzma::stream::LzmaOptions::new_preset(6).unwrap();
    let stream = liblzma::stream::Stream::new_lzma_encoder(&options).unwrap();
    let mut enc = liblzma::write::XzEncoder::new_stream(Vec::new(), stream);
    enc.write_all(content).unwrap();
    enc.finish().unwrap()
}

pub(super) fn holds_no_temporary(dir: &Path) -> bool {
    !std::fs::read_dir(dir)
        .unwrap()
        .flatten()
        .any(|entry| entry.file_name().to_string_lossy().contains(".iqleb-tmp"))
}

pub(super) type Encoder = fn(&[u8]) -> Vec<u8>;

pub(super) fn to_jsonl(input: &Path, out_name: &str) -> Result<String, iqleb_core::IqlebError> {
    let out = input.parent().unwrap().join(out_name);
    let opts = options_for(iqleb_core::OutputFormat::Jsonl);
    iqleb_core::convert(input, &out, &opts, |_| {})?;
    Ok(std::fs::read_to_string(out).unwrap())
}
