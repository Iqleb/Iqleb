use std::path::Path;

use iqleb_core::audio::{AudioOptions, FlacLevel};
use iqleb_core::{ConversionCancellation, ConvertOptions, ConvertReport, IqlebError, OutputFormat};

use crate::common::unqueued::{convert, convert_with_cancellation};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Depth {
    U8,
    S16,
    S24,
    S32,
    F32,
    F64,
}

impl Depth {
    pub const INTEGER: [Depth; 4] = [Depth::U8, Depth::S16, Depth::S24, Depth::S32];

    pub fn bytes(self) -> usize {
        match self {
            Depth::U8 => 1,
            Depth::S16 => 2,
            Depth::S24 => 3,
            Depth::S32 | Depth::F32 => 4,
            Depth::F64 => 8,
        }
    }
}

pub fn signal(depth: Depth, channels: usize, frames: usize) -> Vec<u8> {
    let bits = (depth.bytes() as u32 * 8).min(32);
    let top = (1_i64 << (bits - 1)) - 1;
    let mut state = 0x2545_F491_4F6C_DD1D_u64;
    let mut bytes = Vec::new();
    for frame in 0..frames {
        for channel in 0..channels {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            let noise = ((state >> 40) as i64 % 64) - 32;
            let tone =
                ((frame as f64 * (0.01 + 0.003 * channel as f64)).sin() * 0.6 * top as f64) as i64;
            let value = match frame {
                0..=7 if frame % 2 == 0 => top,
                0..=7 => -top - 1,
                _ => (tone + noise).clamp(-top - 1, top),
            };
            match depth {
                Depth::U8 => bytes.push((value + 128) as u8),
                Depth::S16 => bytes.extend((value as i16).to_le_bytes()),
                Depth::S24 => bytes.extend(&(value as i32).to_le_bytes()[..3]),
                Depth::S32 => bytes.extend((value as i32).to_le_bytes()),
                Depth::F32 => {
                    bytes.extend(((value as f64 / (top + 1) as f64) as f32).to_le_bytes())
                }
                Depth::F64 => bytes
                    .extend((value as f64 / (top + 1) as f64 + frame as f64 * 1e-13).to_le_bytes()),
            }
        }
    }
    bytes
}

fn chunk(id: &[u8; 4], body: &[u8]) -> Vec<u8> {
    let mut out = id.to_vec();
    out.extend((body.len() as u32).to_le_bytes());
    out.extend(body);
    if body.len() % 2 == 1 {
        out.push(0);
    }
    out
}

pub fn fmt_body(rate: u32, channels: u16, depth: Depth) -> Vec<u8> {
    let bytes = depth.bytes() as u16;
    let mut body = Vec::new();
    body.extend(
        (if matches!(depth, Depth::F32 | Depth::F64) {
            3_u16
        } else {
            1
        })
        .to_le_bytes(),
    );
    body.extend(channels.to_le_bytes());
    body.extend(rate.to_le_bytes());
    body.extend((rate * u32::from(channels * bytes)).to_le_bytes());
    body.extend((channels * bytes).to_le_bytes());
    body.extend((bytes * 8).to_le_bytes());
    body
}

pub fn wav_with(rate: u32, channels: u16, depth: Depth, extra: &[Vec<u8>], data: &[u8]) -> Vec<u8> {
    wav_from_fmt(&fmt_body(rate, channels, depth), extra, data)
}

pub fn wav_from_fmt(fmt: &[u8], extra: &[Vec<u8>], data: &[u8]) -> Vec<u8> {
    let mut body = b"WAVE".to_vec();
    body.extend(chunk(b"fmt ", fmt));
    for part in extra {
        body.extend(part);
    }
    body.extend(chunk(b"data", data));
    let mut file = b"RIFF".to_vec();
    file.extend((body.len() as u32).to_le_bytes());
    file.extend(body);
    file
}

pub fn wav(rate: u32, channels: u16, depth: Depth, data: &[u8]) -> Vec<u8> {
    wav_with(rate, channels, depth, &[], data)
}

pub fn info_chunk(fields: &[(&[u8; 4], &str)]) -> Vec<u8> {
    let mut body = b"INFO".to_vec();
    for (id, text) in fields {
        let mut value = text.as_bytes().to_vec();
        value.push(0);
        body.extend(chunk(id, &value));
    }
    chunk(b"LIST", &body)
}

pub fn raw_chunk(id: &[u8; 4], body: &[u8]) -> Vec<u8> {
    chunk(id, body)
}

pub fn rf64_file(ds64_data: u64, data_size: u32, data: &[u8]) -> Vec<u8> {
    let mut ds64 = Vec::new();
    ds64.extend(0_u64.to_le_bytes());
    ds64.extend(ds64_data.to_le_bytes());
    ds64.extend(0_u64.to_le_bytes());
    ds64.extend(0_u32.to_le_bytes());
    let mut body = b"WAVE".to_vec();
    body.extend(raw_chunk(b"ds64", &ds64));
    body.extend(raw_chunk(b"fmt ", &fmt_body(44_100, 2, Depth::S16)));
    body.extend(b"data");
    body.extend(data_size.to_le_bytes());
    body.extend(data);
    let mut file = b"RF64".to_vec();
    file.extend(u32::MAX.to_le_bytes());
    file.extend(body);
    file
}

pub fn position_of(bytes: &[u8], id: &[u8; 4]) -> usize {
    bytes.windows(4).position(|window| window == id).unwrap()
}

pub fn mp3_fixture(name: &str) -> Vec<u8> {
    std::fs::read(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/mp3")
            .join(name),
    )
    .unwrap()
}

#[derive(Debug, PartialEq, Eq)]
pub struct WavParts {
    pub tag: u16,
    pub channels: u16,
    pub rate: u32,
    pub bits: u16,
    pub data: Vec<u8>,
    pub chunks: Vec<[u8; 4]>,
}

pub fn parse_wav(bytes: &[u8]) -> WavParts {
    assert_eq!(&bytes[8..12], b"WAVE");
    let mut parts = WavParts {
        tag: 0,
        channels: 0,
        rate: 0,
        bits: 0,
        data: Vec::new(),
        chunks: Vec::new(),
    };
    let mut at = 12;
    while at + 8 <= bytes.len() {
        let id: [u8; 4] = bytes[at..at + 4].try_into().unwrap();
        let size = u32::from_le_bytes(bytes[at + 4..at + 8].try_into().unwrap()) as usize;
        let body = &bytes[at + 8..(at + 8 + size).min(bytes.len())];
        parts.chunks.push(id);
        match &id {
            b"fmt " => {
                parts.tag = u16::from_le_bytes(body[..2].try_into().unwrap());
                parts.channels = u16::from_le_bytes(body[2..4].try_into().unwrap());
                parts.rate = u32::from_le_bytes(body[4..8].try_into().unwrap());
                parts.bits = u16::from_le_bytes(body[14..16].try_into().unwrap());
            }
            b"data" => parts.data = body.to_vec(),
            _ => {}
        }
        at += 8 + size + (size & 1);
    }
    parts
}

pub fn options(to: OutputFormat) -> ConvertOptions {
    ConvertOptions {
        to,
        ..ConvertOptions::default()
    }
}

pub fn flac_options(level: u8) -> ConvertOptions {
    ConvertOptions {
        to: OutputFormat::Flac,
        audio: AudioOptions {
            flac_level: Some(FlacLevel::new(level).unwrap()),
            ..AudioOptions::default()
        },
        ..ConvertOptions::default()
    }
}

pub fn run(input: &Path, output: &Path, to: OutputFormat) -> Result<ConvertReport, IqlebError> {
    convert(input, output, &options(to), |_| {})
}

pub fn run_with(
    input: &Path,
    output: &Path,
    options: &ConvertOptions,
) -> Result<ConvertReport, IqlebError> {
    convert(input, output, options, |_| {})
}

pub fn run_cancelled(
    input: &Path,
    output: &Path,
    to: OutputFormat,
    cancellation: &ConversionCancellation,
) -> Result<ConvertReport, IqlebError> {
    convert_with_cancellation(input, output, &options(to), cancellation, |_| {})
}

pub fn names(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

pub fn aiff_with(
    extended_rate: [u8; 10],
    channels: u16,
    frames: u32,
    bits: u16,
    compression: Option<&[u8; 4]>,
    extra: &[Vec<u8>],
    sound: &[u8],
) -> Vec<u8> {
    fn chunk_be(id: &[u8; 4], body: &[u8]) -> Vec<u8> {
        let mut out = id.to_vec();
        out.extend((body.len() as u32).to_be_bytes());
        out.extend(body);
        if body.len() % 2 == 1 {
            out.push(0);
        }
        out
    }
    let mut comm = Vec::new();
    comm.extend(channels.to_be_bytes());
    comm.extend(frames.to_be_bytes());
    comm.extend(bits.to_be_bytes());
    comm.extend(extended_rate);
    if let Some(kind) = compression {
        comm.extend(kind);
        comm.extend([4, b'n', b'a', b'm', b'e', 0]);
    }
    let mut body = if compression.is_some() {
        b"AIFC".to_vec()
    } else {
        b"AIFF".to_vec()
    };
    body.extend(chunk_be(b"COMM", &comm));
    for part in extra {
        body.extend(part);
    }
    let mut ssnd = vec![0; 8];
    ssnd.extend(sound);
    body.extend(chunk_be(b"SSND", &ssnd));
    let mut file = b"FORM".to_vec();
    file.extend((body.len() as u32).to_be_bytes());
    file.extend(body);
    file
}

pub fn aiff_text(id: &[u8; 4], text: &str) -> Vec<u8> {
    let mut out = id.to_vec();
    out.extend((text.len() as u32).to_be_bytes());
    out.extend(text.as_bytes());
    if text.len() % 2 == 1 {
        out.push(0);
    }
    out
}

pub const RATE_44100: [u8; 10] = [0x40, 0x0E, 0xAC, 0x44, 0, 0, 0, 0, 0, 0];
pub const RATE_48000: [u8; 10] = [0x40, 0x0E, 0xBB, 0x80, 0, 0, 0, 0, 0, 0];

pub fn swapped(data: &[u8], width: usize) -> Vec<u8> {
    data.chunks(width)
        .flat_map(|sample| sample.iter().rev().copied().collect::<Vec<_>>())
        .collect()
}

pub fn flac_blocks(bytes: &[u8]) -> Vec<(u8, Vec<u8>)> {
    assert_eq!(&bytes[..4], b"fLaC");
    let mut at = 4;
    let mut blocks = Vec::new();
    loop {
        let kind = bytes[at] & 0x7F;
        let last = bytes[at] & 0x80 != 0;
        let size = usize::from(bytes[at + 1]) << 16
            | usize::from(bytes[at + 2]) << 8
            | usize::from(bytes[at + 3]);
        blocks.push((kind, bytes[at + 4..at + 4 + size].to_vec()));
        at += 4 + size;
        if last {
            return blocks;
        }
    }
}

pub fn flac_audio_start(bytes: &[u8]) -> usize {
    4 + flac_blocks(bytes)
        .iter()
        .map(|(_, body)| 4 + body.len())
        .sum::<usize>()
}

pub fn vorbis_entries(block: &[u8]) -> Vec<String> {
    let vendor = u32::from_le_bytes(block[..4].try_into().unwrap()) as usize;
    let mut at = 4 + vendor;
    let count = u32::from_le_bytes(block[at..at + 4].try_into().unwrap());
    at += 4;
    (0..count)
        .map(|_| {
            let size = u32::from_le_bytes(block[at..at + 4].try_into().unwrap()) as usize;
            let entry = String::from_utf8(block[at + 4..at + 4 + size].to_vec()).unwrap();
            at += 4 + size;
            entry
        })
        .collect()
}

pub fn flac_streaminfo(bytes: &[u8]) -> (u32, u16, u16, u64) {
    let body = &flac_blocks(bytes)[0].1;
    let packed = u64::from_be_bytes(body[10..18].try_into().unwrap());
    (
        (packed >> 44) as u32,
        ((packed >> 41) & 7) as u16 + 1,
        ((packed >> 36) & 31) as u16 + 1,
        packed & ((1 << 36) - 1),
    )
}

pub fn convert_cancelled_midway(
    input: &Path,
    output: &Path,
    to: OutputFormat,
) -> Result<ConvertReport, IqlebError> {
    let cancellation = ConversionCancellation::new();
    let calls = std::cell::Cell::new(0);
    convert_with_cancellation(input, output, &options(to), &cancellation, |_| {
        calls.set(calls.get() + 1);
        if calls.get() == 3 {
            cancellation.cancel();
        }
    })
}
