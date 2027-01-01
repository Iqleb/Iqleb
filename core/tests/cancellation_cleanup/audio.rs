use std::path::Path;

use iqleb_core::audio::AudioOptions;
use iqleb_core::{ConvertOptions, OutputFormat};
use tempfile::TempDir;

use super::{converted, fixture_copy, sweep_every_route};

const SAMPLES: usize = 200_000;

fn check(input: &Path) {
    let options = ConvertOptions {
        audio: AudioOptions {
            sample_rate: Some(16_000),
            ..AudioOptions::default()
        },
        ..ConvertOptions::default()
    };
    let sweep = sweep_every_route(input, &options);
    println!("{}: {sweep:?}", input.display());
}

fn wav() -> Vec<u8> {
    let data_len = (SAMPLES * 2) as u32;
    let mut bytes = b"RIFF".to_vec();
    bytes.extend((36 + data_len).to_le_bytes());
    bytes.extend(b"WAVEfmt ");
    bytes.extend(16u32.to_le_bytes());
    bytes.extend(1u16.to_le_bytes());
    bytes.extend(1u16.to_le_bytes());
    bytes.extend(8000u32.to_le_bytes());
    bytes.extend(16000u32.to_le_bytes());
    bytes.extend(2u16.to_le_bytes());
    bytes.extend(16u16.to_le_bytes());
    bytes.extend(b"data");
    bytes.extend(data_len.to_le_bytes());
    for index in 0..SAMPLES {
        bytes.extend(((index % 200) as i16 - 100).to_le_bytes());
    }
    bytes
}

fn check_converted(to: OutputFormat) {
    let dir = TempDir::new().unwrap();
    check(&converted(dir.path(), "in.wav", &wav(), to));
}

fn check_fixture(name: &str) {
    let dir = TempDir::new().unwrap();
    check(&fixture_copy(dir.path(), name));
}

#[test]
fn wav_routes_clean_up() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("in.wav");
    std::fs::write(&path, wav()).unwrap();
    check(&path);
}

#[test]
fn flac_routes_clean_up() {
    check_converted(OutputFormat::Flac);
}

#[test]
fn aiff_routes_clean_up() {
    check_converted(OutputFormat::Aiff);
}

#[test]
fn au_routes_clean_up() {
    check_converted(OutputFormat::Au);
}

#[test]
fn caf_routes_clean_up() {
    check_converted(OutputFormat::Caf);
}

#[test]
fn mp3_routes_clean_up() {
    check_fixture("mp3/cbr_stereo.mp3");
}

#[test]
fn ogg_vorbis_routes_clean_up() {
    check_fixture("ogg-vorbis/stereo-tagged.ogg");
}

#[test]
fn m4a_alac_routes_clean_up() {
    check_fixture("m4a/stereo16.m4a");
}
