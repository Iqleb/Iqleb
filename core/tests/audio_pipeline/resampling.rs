use std::path::Path;

use iqleb_core::audio::{AudioOptions, SampleFormat, CHUNK_SAMPLES};

use super::support::{
    convert_with, open_caps, read_test_file, spec, write_constant, write_sine, TestDecoder,
    TestEncoder, LOSSLESS,
};

fn resample(dir: &Path, rate: u32) -> (Vec<f32>, u64) {
    let input = dir.join("in.tc");
    let options = AudioOptions {
        sample_rate: Some(rate),
        ..AudioOptions::default()
    };
    let report = convert_with(
        &input,
        &dir.join("out.tc"),
        &mut TestDecoder::open(&input),
        &mut TestEncoder::new(open_caps(LOSSLESS)),
        &options,
        &Default::default(),
    )
    .unwrap();
    let (_, declared, payload) = read_test_file(&dir.join("out.tc"));
    assert_eq!(declared, report.frames_out);
    let samples = payload
        .as_chunks::<4>()
        .0
        .iter()
        .map(|bytes| f32::from_le_bytes(*bytes))
        .collect();
    (samples, report.frames_out)
}

fn interior(samples: &[f32]) -> &[f32] {
    &samples[1_000..samples.len() - 1_000]
}

fn rms(samples: &[f32]) -> f64 {
    (samples.iter().map(|s| f64::from(*s).powi(2)).sum::<f64>() / samples.len() as f64).sqrt()
}

fn peak(samples: &[f32]) -> f64 {
    samples
        .iter()
        .map(|s| f64::from(s.abs()))
        .fold(0.0, f64::max)
}

#[test]
fn a_constant_signal_keeps_its_level_through_resampling() {
    let dir = tempfile::tempdir().unwrap();
    write_constant(
        &dir.path().join("in.tc"),
        &spec(44_100, 1, SampleFormat::F32),
        44_100,
        0.5,
    );
    let (samples, frames) = resample(dir.path(), 48_000);

    assert_eq!(frames, 48_000);
    assert!(interior(&samples).iter().all(|s| (s - 0.5).abs() < 1e-5));
}

#[test]
fn a_tone_in_the_passband_keeps_its_amplitude() {
    let dir = tempfile::tempdir().unwrap();
    write_sine(
        &dir.path().join("in.tc"),
        &spec(44_100, 1, SampleFormat::F32),
        44_100,
        1_000.0,
        0.5,
    );
    let (samples, _) = resample(dir.path(), 48_000);

    let level = rms(interior(&samples));
    assert!((level - 0.5 / 2.0_f64.sqrt()).abs() < 0.002, "{level}");
    assert!(peak(interior(&samples)) < 0.505);
}

#[test]
fn downsampling_removes_a_tone_above_the_new_nyquist_frequency() {
    let dir = tempfile::tempdir().unwrap();
    let source = spec(48_000, 1, SampleFormat::F32);
    write_sine(&dir.path().join("in.tc"), &source, 48_000, 12_000.0, 0.5);
    let (samples, frames) = resample(dir.path(), 16_000);
    assert_eq!(frames, 16_000);
    assert!(
        peak(interior(&samples)) < 0.01,
        "{}",
        peak(interior(&samples))
    );

    write_sine(&dir.path().join("in.tc"), &source, 48_000, 1_000.0, 0.5);
    let (samples, _) = resample(dir.path(), 16_000);
    assert!((peak(interior(&samples)) - 0.5).abs() < 0.01);
}

#[test]
fn upsampling_produces_the_expected_number_of_frames() {
    let dir = tempfile::tempdir().unwrap();
    write_sine(
        &dir.path().join("in.tc"),
        &spec(8_000, 1, SampleFormat::F32),
        8_000,
        300.0,
        0.5,
    );
    let (samples, frames) = resample(dir.path(), 48_000);

    assert_eq!(frames, 48_000);
    assert_eq!(samples.len(), 48_000);
}

#[test]
fn resampling_the_same_file_twice_gives_identical_bytes() {
    let dir = tempfile::tempdir().unwrap();
    write_sine(
        &dir.path().join("in.tc"),
        &spec(44_100, 1, SampleFormat::F32),
        20_000,
        440.0,
        0.8,
    );
    let (first, _) = resample(dir.path(), 32_000);
    let (second, _) = resample(dir.path(), 32_000);

    assert_eq!(first, second);
}

#[test]
fn every_channel_of_a_multichannel_source_is_resampled_alike() {
    let dir = tempfile::tempdir().unwrap();
    write_sine(
        &dir.path().join("in.tc"),
        &spec(44_100, 2, SampleFormat::F32),
        20_000,
        440.0,
        0.5,
    );
    let options = AudioOptions {
        sample_rate: Some(48_000),
        ..AudioOptions::default()
    };
    let input = dir.path().join("in.tc");
    convert_with(
        &input,
        &dir.path().join("out.tc"),
        &mut TestDecoder::open(&input),
        &mut TestEncoder::new(open_caps(LOSSLESS)),
        &options,
        &Default::default(),
    )
    .unwrap();
    let (_, _, payload) = read_test_file(&dir.path().join("out.tc"));

    assert!(payload
        .as_chunks::<8>()
        .0
        .iter()
        .all(|frame| frame[..4] == frame[4..]));
}

#[test]
fn downsampling_still_asks_the_decoder_for_at_most_one_chunk_of_samples() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("in.tc");
    write_constant(&input, &spec(96_000, 2, SampleFormat::F32), 100, 0.5);
    let options = AudioOptions {
        sample_rate: Some(48_000),
        ..AudioOptions::default()
    };
    let mut decoder = TestDecoder::open(&input);
    convert_with(
        &input,
        &dir.path().join("out.tc"),
        &mut decoder,
        &mut TestEncoder::new(open_caps(LOSSLESS)),
        &options,
        &Default::default(),
    )
    .unwrap();

    assert_eq!(decoder.largest_request, CHUNK_SAMPLES / 2);
}
