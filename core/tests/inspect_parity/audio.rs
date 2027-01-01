use super::support::converted_file;
use std::path::{Path, PathBuf};

use iqleb_core::{inspect, AudioInspection, InputFormat, OutputFormat};
use tempfile::TempDir;

struct Shape {
    rate: u32,
    channels: u16,
    bits: u16,
    frames: u32,
}

const SHAPES: [Shape; 4] = [
    Shape {
        rate: 8_000,
        channels: 1,
        bits: 8,
        frames: 800,
    },
    Shape {
        rate: 44_100,
        channels: 2,
        bits: 16,
        frames: 4_411,
    },
    Shape {
        rate: 48_000,
        channels: 6,
        bits: 24,
        frames: 97,
    },
    Shape {
        rate: 96_000,
        channels: 2,
        bits: 24,
        frames: 12_000,
    },
];

fn wave(shape: &Shape) -> Vec<u8> {
    let align = shape.channels * (shape.bits / 8);
    let data: Vec<u8> = (0..shape.frames * u32::from(align))
        .map(|n| (n % 251) as u8)
        .collect();
    let mut bytes = b"RIFF".to_vec();
    bytes.extend((36 + data.len() as u32 + data.len() as u32 % 2).to_le_bytes());
    bytes.extend(b"WAVEfmt ");
    bytes.extend(16u32.to_le_bytes());
    bytes.extend(1u16.to_le_bytes());
    bytes.extend(shape.channels.to_le_bytes());
    bytes.extend(shape.rate.to_le_bytes());
    bytes.extend((shape.rate * u32::from(align)).to_le_bytes());
    bytes.extend(align.to_le_bytes());
    bytes.extend(shape.bits.to_le_bytes());
    bytes.extend(b"data");
    bytes.extend((data.len() as u32).to_le_bytes());
    bytes.extend(&data);
    bytes.resize(bytes.len() + data.len() % 2, 0);
    bytes
}

fn written_shape(path: &Path) -> Shape {
    let bytes = std::fs::read(path).expect("read WAV");
    let word = |at: usize| u16::from_le_bytes([bytes[at], bytes[at + 1]]);
    let long = |at: usize| u32::from_le_bytes(bytes[at..at + 4].try_into().expect("four bytes"));
    assert_eq!(&bytes[..4], b"RIFF");
    let (mut at, mut format, mut data) = (12, None, None);
    while at + 8 <= bytes.len() {
        let size = long(at + 4) as usize;
        match &bytes[at..at + 4] {
            b"fmt " => format = Some((word(at + 10), long(at + 12), word(at + 22))),
            b"data" => data = Some(size),
            _ => {}
        }
        at += 8 + size + size % 2;
    }
    let (channels, rate, bits) = format.expect("fmt chunk");
    let align = usize::from(channels) * usize::from(bits.div_ceil(8));
    Shape {
        rate,
        channels,
        bits,
        frames: (data.expect("data chunk") / align) as u32,
    }
}

fn described(input: &Path) -> (InputFormat, AudioInspection) {
    let info = inspect(input, None).expect("inspect");
    (info.format, info.audio.expect("audio"))
}

fn stored_bits(format: InputFormat, shape: &Shape) -> u16 {
    if format == InputFormat::M4a {
        shape.bits.max(16)
    } else {
        shape.bits
    }
}

fn assert_reports(input: &Path, format: InputFormat, shape: &Shape) {
    let (detected, reported) = described(input);
    assert_eq!(detected, format);
    let (_dir, wave_file) = if format == InputFormat::Wav {
        let (_between, au) = converted_file(input, OutputFormat::Au);
        converted_file(&au, OutputFormat::Wav)
    } else {
        converted_file(input, OutputFormat::Wav)
    };
    let written = written_shape(&wave_file);
    assert_eq!(
        (reported.sample_rate, reported.channels, reported.bit_depth),
        (written.rate, written.channels, Some(written.bits))
    );
    assert_eq!(
        (written.rate, written.channels, written.bits, written.frames),
        (
            shape.rate,
            shape.channels,
            stored_bits(format, shape),
            shape.frames
        )
    );
    let seconds = f64::from(written.frames) / f64::from(written.rate);
    let reported_seconds = reported.duration_seconds.expect("duration");
    assert!(
        (reported_seconds - seconds).abs() < 1e-9,
        "{reported_seconds} against {seconds}"
    );
}

fn source(shape: &Shape) -> (TempDir, PathBuf) {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("a.wav");
    std::fs::write(&path, wave(shape)).expect("write input");
    (dir, path)
}

fn check(to: OutputFormat, format: InputFormat) {
    for shape in &SHAPES {
        let (_source, wave_file) = source(shape);
        let (_dir, input) = converted_file(&wave_file, to);
        assert_reports(&input, format, shape);
    }
}

#[test]
fn wav_shapes() {
    for shape in &SHAPES {
        let (_dir, input) = source(shape);
        assert_reports(&input, InputFormat::Wav, shape);
    }
}

#[test]
fn flac_shapes() {
    check(OutputFormat::Flac, InputFormat::Flac);
}

#[test]
fn aiff_shapes() {
    check(OutputFormat::Aiff, InputFormat::Aiff);
}

#[test]
fn au_shapes() {
    check(OutputFormat::Au, InputFormat::Au);
}

#[test]
fn caf_shapes() {
    check(OutputFormat::Caf, InputFormat::Caf);
}

#[test]
fn alac_in_m4a_shapes() {
    check(OutputFormat::M4a, InputFormat::M4a);
}
