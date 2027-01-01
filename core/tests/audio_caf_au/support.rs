use std::path::{Path, PathBuf};

pub use crate::audio_hostile::support::*;

use iqleb_core::audio::{AuEncoding, AudioOptions};
use iqleb_core::{ConvertOptions, IqlebError, OutputFormat};

pub const AU_MULAW: u32 = 1;
pub const AU_S8: u32 = 2;
pub const AU_S16: u32 = 3;
pub const AU_S24: u32 = 4;
pub const AU_S32: u32 = 5;
pub const AU_F32: u32 = 6;
pub const AU_F64: u32 = 7;
pub const AU_ALAW: u32 = 27;

pub const CAF_FLOAT: u32 = 1;
pub const CAF_LITTLE: u32 = 2;

pub fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/caf_au")
        .join(name)
}

pub fn au_header(code: u32, rate: u32, channels: u32, size: u32, notes: &[u8]) -> Vec<u8> {
    let mut out = b".snd".to_vec();
    out.extend((24 + notes.len() as u32).to_be_bytes());
    out.extend(size.to_be_bytes());
    out.extend(code.to_be_bytes());
    out.extend(rate.to_be_bytes());
    out.extend(channels.to_be_bytes());
    out.extend(notes);
    out
}

pub fn au_file(code: u32, rate: u32, channels: u32, data: &[u8], notes: &[u8]) -> Vec<u8> {
    let mut out = au_header(code, rate, channels, data.len() as u32, notes);
    out.extend(data);
    out
}

pub fn caf_desc(
    rate: f64,
    kind: &[u8; 4],
    flags: u32,
    bytes_per_packet: u32,
    frames_per_packet: u32,
    channels: u32,
    bits: u32,
) -> Vec<u8> {
    let mut out = rate.to_be_bytes().to_vec();
    out.extend(kind);
    for value in [flags, bytes_per_packet, frames_per_packet, channels, bits] {
        out.extend(value.to_be_bytes());
    }
    out
}

pub fn caf_sized(kind: &[u8; 4], size: i64, body: &[u8]) -> Vec<u8> {
    let mut out = kind.to_vec();
    out.extend(size.to_be_bytes());
    out.extend(body);
    out
}

pub fn caf_chunk(kind: &[u8; 4], body: &[u8]) -> Vec<u8> {
    caf_sized(kind, body.len() as i64, body)
}

pub fn caf_data(payload: &[u8]) -> Vec<u8> {
    let mut body = 0_u32.to_be_bytes().to_vec();
    body.extend(payload);
    caf_chunk(b"data", &body)
}

pub fn caf_file(chunks: &[Vec<u8>]) -> Vec<u8> {
    let mut out = b"caff\0\x01\0\0".to_vec();
    chunks.iter().for_each(|chunk| out.extend(chunk));
    out
}

pub fn caf_pcm(
    rate: u32,
    channels: u32,
    bits: u32,
    flags: u32,
    payload: &[u8],
    extra: &[Vec<u8>],
) -> Vec<u8> {
    let desc = caf_desc(
        f64::from(rate),
        b"lpcm",
        flags,
        channels * bits / 8,
        1,
        channels,
        bits,
    );
    let mut chunks = vec![caf_chunk(b"desc", &desc)];
    chunks.extend(extra.iter().cloned());
    chunks.push(caf_data(payload));
    caf_file(&chunks)
}

pub fn caf_info(entries: &[(&str, &str)]) -> Vec<u8> {
    let mut body = (entries.len() as u32).to_be_bytes().to_vec();
    for (key, value) in entries {
        body.extend(key.as_bytes());
        body.push(0);
        body.extend(value.as_bytes());
        body.push(0);
    }
    caf_chunk(b"info", &body)
}

pub fn write_file(dir: &Path, name: &str, bytes: &[u8]) -> PathBuf {
    let path = dir.join(name);
    std::fs::write(&path, bytes).unwrap();
    path
}

pub fn convert_to(
    bytes: &[u8],
    input_extension: &str,
    to: OutputFormat,
) -> Result<Vec<u8>, IqlebError> {
    convert_with(bytes, input_extension, to, AudioOptions::default()).map(|(output, _)| output)
}

pub fn convert_with(
    bytes: &[u8],
    input_extension: &str,
    to: OutputFormat,
    audio: AudioOptions,
) -> Result<(Vec<u8>, iqleb_core::ConvertReport), IqlebError> {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), &format!("in.{input_extension}"), bytes);
    let output = dir.path().join(format!("out.{}", extension(to)));
    let options = ConvertOptions {
        to,
        audio,
        ..ConvertOptions::default()
    };
    let report = run_with(&input, &output, &options)?;
    Ok((std::fs::read(output).unwrap(), report))
}

pub fn to_wav(bytes: &[u8], input_extension: &str) -> Result<WavParts, IqlebError> {
    convert_to(bytes, input_extension, OutputFormat::Wav).map(|wav| parse_wav(&wav))
}

pub fn flac_tags(flac: &[u8]) -> Vec<String> {
    flac_blocks(flac)
        .into_iter()
        .filter(|(kind, _)| *kind == 4)
        .flat_map(|(_, body)| vorbis_entries(&body))
        .collect()
}

pub fn au_options(encoding: AuEncoding) -> AudioOptions {
    AudioOptions {
        au_encoding: Some(encoding),
        ..AudioOptions::default()
    }
}

pub fn be(data: &[u8], width: usize) -> Vec<u8> {
    swapped(data, width)
}

pub fn sign_flipped(data: &[u8]) -> Vec<u8> {
    data.iter().map(|byte| byte ^ 0x80).collect()
}

pub struct AuParts {
    pub code: u32,
    pub rate: u32,
    pub channels: u32,
    pub size: u32,
    pub notes: String,
    pub data: Vec<u8>,
}

pub fn parse_au(bytes: &[u8]) -> AuParts {
    assert_eq!(&bytes[..4], b".snd");
    let field = |at: usize| u32::from_be_bytes(bytes[at..at + 4].try_into().unwrap());
    let offset = field(4) as usize;
    AuParts {
        code: field(12),
        rate: field(16),
        channels: field(20),
        size: field(8),
        notes: String::from_utf8_lossy(&bytes[24..offset])
            .trim_end_matches('\0')
            .to_string(),
        data: bytes[offset..].to_vec(),
    }
}

pub struct CafParts {
    pub desc: Vec<u8>,
    pub data: Vec<u8>,
    pub data_size: i64,
    pub chunks: Vec<[u8; 4]>,
    pub info: Vec<(String, String)>,
}

pub fn parse_caf(bytes: &[u8]) -> CafParts {
    assert_eq!(&bytes[..4], b"caff");
    let mut parts = CafParts {
        desc: Vec::new(),
        data: Vec::new(),
        data_size: 0,
        chunks: Vec::new(),
        info: Vec::new(),
    };
    let mut at = 8;
    while at + 12 <= bytes.len() {
        let kind: [u8; 4] = bytes[at..at + 4].try_into().unwrap();
        let size = i64::from_be_bytes(bytes[at + 4..at + 12].try_into().unwrap());
        let end = (at + 12 + size as usize).min(bytes.len());
        let body = &bytes[at + 12..end];
        parts.chunks.push(kind);
        match &kind {
            b"desc" => parts.desc = body.to_vec(),
            b"data" => {
                parts.data_size = size;
                parts.data = body[4..].to_vec();
            }
            b"info" => {
                let mut strings = body[4..].split(|byte| *byte == 0);
                while let (Some(key), Some(value)) = (strings.next(), strings.next()) {
                    parts.info.push((
                        String::from_utf8_lossy(key).into_owned(),
                        String::from_utf8_lossy(value).into_owned(),
                    ));
                }
            }
            _ => {}
        }
        at = end;
    }
    parts
}
