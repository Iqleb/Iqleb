use std::path::PathBuf;

use iqleb_core::OutputFormat;

use super::g711_tables::{alaw_level, mulaw_level};
use super::support::*;

fn level(frame: usize, channel: usize) -> i32 {
    ((frame * 37 + channel * 1009) % 4001) as i32 - 2000
}

fn linear(frames: usize, channels: usize, depth: Depth) -> Vec<u8> {
    let mut out = Vec::new();
    for frame in 0..frames {
        for channel in 0..channels {
            let value = level(frame, channel);
            match depth {
                Depth::S16 => out.extend((value as i16).to_le_bytes()),
                Depth::S24 => out.extend(&(value * 256).to_le_bytes()[..3]),
                _ => out.extend((value as f32 / 8192.0).to_le_bytes()),
            }
        }
    }
    out
}

fn expand(frames: usize, channels: usize, decode: fn(u8) -> i16) -> Vec<u8> {
    (0..frames)
        .flat_map(|frame| (0..channels).map(move |channel| (frame * 7 + channel * 61) % 256))
        .flat_map(|code| decode(code as u8).to_le_bytes())
        .collect()
}

fn convert_fixture(name: &str, to: OutputFormat) -> Vec<u8> {
    let bytes = std::fs::read(fixture(name)).unwrap();
    convert_to(&bytes, name.rsplit('.').next().unwrap(), to).unwrap()
}

fn check(name: &str, rate: u32, channels: u16, bits: u16, expected: Vec<u8>) {
    let float = bits == 32 && name.starts_with("float");
    let wav = parse_wav(&convert_fixture(name, OutputFormat::Wav));
    assert_eq!(
        (wav.rate, wav.channels, wav.bits),
        (rate, channels, bits),
        "{name}"
    );
    assert_eq!(wav.data, expected, "{name}");
    for to in [OutputFormat::Flac, OutputFormat::Caf, OutputFormat::Aiff] {
        if float && to == OutputFormat::Flac {
            continue;
        }
        let converted = convert_fixture(name, to);
        let again = parse_wav(&convert_to(&converted, extension(to), OutputFormat::Wav).unwrap());
        assert_eq!(again.data, expected, "{name} via {to:?}");
    }
}

#[test]
fn the_caf_fixtures_convert_to_exact_pcm() {
    check("mono16-le.caf", 22_050, 1, 16, linear(800, 1, Depth::S16));
    check("stereo24-be.caf", 48_000, 2, 24, linear(600, 2, Depth::S24));
    check("float32-le.caf", 44_100, 2, 32, linear(500, 2, Depth::F32));
    check(
        "unknown-size.caf",
        16_000,
        1,
        16,
        linear(700, 1, Depth::S16),
    );
}

#[test]
fn the_au_fixtures_convert_to_exact_pcm() {
    check("mono24.au", 96_000, 1, 24, linear(700, 1, Depth::S24));
    check("stereo16.au", 44_100, 2, 16, linear(800, 2, Depth::S16));
    check("float32.au", 44_100, 2, 32, linear(500, 2, Depth::F32));
}

#[test]
fn the_telephony_fixtures_decode_to_the_g711_levels() {
    check("mulaw-8k.au", 8_000, 1, 16, expand(1_600, 1, mulaw_level));
    check("alaw-8k.au", 8_000, 2, 16, expand(900, 2, alaw_level));
}

#[test]
fn the_fixture_tags_are_carried() {
    let flac = convert_fixture("mono16-le.caf", OutputFormat::Flac);
    let tags = flac_tags(&flac);
    for expected in ["TITLE=Voice memo", "ARTIST=Phone", "DATE=2021"] {
        assert!(tags.iter().any(|tag| tag == expected), "{tags:?}");
    }
    let flac = convert_fixture("mulaw-8k.au", OutputFormat::Flac);
    let tags = flac_tags(&flac);
    assert!(tags.contains(&"TITLE=Line one".to_string()), "{tags:?}");
    assert!(tags.contains(&"COMMENT=telephony".to_string()), "{tags:?}");
}

fn m4a_pcm(name: &str) -> Vec<u8> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/m4a")
        .join(name);
    let dir = tempfile::tempdir().unwrap();
    let output = dir.path().join("out.wav");
    run(&path, &output, OutputFormat::Wav).unwrap();
    parse_wav(&std::fs::read(output).unwrap()).data
}

#[test]
fn alac_in_caf_matches_the_same_packets_in_m4a() {
    for (caf, m4a, rate, channels, bits) in [
        ("alac-stereo16.caf", "stereo16.m4a", 44_100, 2, 16),
        ("alac-mono24.caf", "mono24.m4a", 48_000, 1, 24),
    ] {
        let expected = m4a_pcm(m4a);
        let wav = parse_wav(&convert_fixture(caf, OutputFormat::Wav));
        assert_eq!((wav.channels, wav.bits), (channels, bits), "{caf}");
        assert_eq!(wav.rate, rate, "{caf}");
        assert_eq!(wav.data, expected, "{caf}");
    }
}
