use crate::common::{convert_to, write_file};
use crate::support::{assert_all_deterministic, fixture};
use iqleb_core::OutputFormat;
use std::path::{Path, PathBuf};

fn tone(dir: &Path) -> PathBuf {
    let samples: Vec<u8> = (0..16_000i32)
        .flat_map(|index| (((index * 211) % 30_000 - 15_000) as i16).to_le_bytes())
        .collect();
    let mut bytes = b"RIFF".to_vec();
    bytes.extend((36 + samples.len() as u32).to_le_bytes());
    bytes.extend(b"WAVEfmt ");
    bytes.extend(16u32.to_le_bytes());
    bytes.extend(1u16.to_le_bytes());
    bytes.extend(2u16.to_le_bytes());
    bytes.extend(8_000u32.to_le_bytes());
    bytes.extend(32_000u32.to_le_bytes());
    bytes.extend(4u16.to_le_bytes());
    bytes.extend(16u16.to_le_bytes());
    bytes.extend(b"data");
    bytes.extend((samples.len() as u32).to_le_bytes());
    bytes.extend(samples);
    write_file(dir, "tone.wav", bytes)
}

fn audio_is_deterministic(to: OutputFormat) {
    let dir = tempfile::tempdir().unwrap();
    let wave = tone(dir.path());
    let lossless = convert_to(&wave, OutputFormat::Flac);
    let mut inputs = vec![fixture("video/mp4-h264-flac.mp4")];
    if to != OutputFormat::Wav {
        inputs.push(wave);
    }
    if to != OutputFormat::Flac {
        inputs.push(lossless);
    }
    assert_all_deterministic(&inputs, to);
}

fn video_is_deterministic(to: OutputFormat, names: &[&str]) {
    let inputs: Vec<_> = names
        .iter()
        .map(|name| fixture(&format!("video/{name}")))
        .collect();
    assert_all_deterministic(&inputs, to);
}

#[test]
fn wav_writer_is_deterministic() {
    audio_is_deterministic(OutputFormat::Wav);
}

#[test]
fn aiff_writer_is_deterministic() {
    audio_is_deterministic(OutputFormat::Aiff);
}

#[test]
fn flac_writer_is_deterministic() {
    audio_is_deterministic(OutputFormat::Flac);
}

#[test]
fn m4a_writer_is_deterministic() {
    audio_is_deterministic(OutputFormat::M4a);
}

#[test]
fn caf_writer_is_deterministic() {
    audio_is_deterministic(OutputFormat::Caf);
}

#[test]
fn au_writer_is_deterministic() {
    audio_is_deterministic(OutputFormat::Au);
}

#[test]
fn mp4_writer_is_deterministic() {
    video_is_deterministic(
        OutputFormat::Mp4,
        &["mkv-h264-two-aac-subtitle.mkv", "ts-h264-aac-adts.ts"],
    );
}

#[test]
fn mov_writer_is_deterministic() {
    video_is_deterministic(OutputFormat::Mov, &["mp4-h264-aac.mp4"]);
}

#[test]
fn mkv_writer_is_deterministic() {
    video_is_deterministic(
        OutputFormat::Mkv,
        &["mp4-h264-aac-timed-text.mp4", "webm-vp8-vorbis.webm"],
    );
}

#[test]
fn webm_writer_is_deterministic() {
    video_is_deterministic(OutputFormat::Webm, &["mkv-vp9-opus-chapters.mkv"]);
}

#[test]
fn three_gp_writer_is_deterministic() {
    video_is_deterministic(OutputFormat::ThreeGp, &["mp4-h264-aac.mp4"]);
}

#[test]
fn three_g2_writer_is_deterministic() {
    video_is_deterministic(OutputFormat::ThreeG2, &["mp4-h264-aac.mp4"]);
}

#[test]
fn m4v_writer_is_deterministic() {
    video_is_deterministic(OutputFormat::M4v, &["mp4-h264-aac.mp4"]);
}
