use std::f64::consts::PI;
use std::path::Path;

use iqleb_core::audio::{convert_audio, AudioOptions, AudioRequest, SampleFormat};
use iqleb_core::{ConversionCancellation, OnExisting};

use super::support::{
    open_caps, read_test_file, spec, write_test_file, Tamper, TamperedDecoder, TestDecoder,
    TestEncoder, LOSSLESS,
};

fn sinc(x: f64) -> f64 {
    if x == 0.0 {
        1.0
    } else {
        (PI * x).sin() / (PI * x)
    }
}

fn blackman(u: f64) -> f64 {
    if u.abs() >= 1.0 {
        0.0
    } else {
        0.42 + 0.5 * (PI * u).cos() + 0.08 * (2.0 * PI * u).cos()
    }
}

fn reference(samples: &[f64], from: u32, to: u32) -> Vec<f64> {
    let cutoff = (f64::from(to) / f64::from(from)).min(1.0);
    let half = (16.0 / cutoff).ceil() as i64;
    let length = (samples.len() as u128 * u128::from(to)).div_ceil(u128::from(from)) as usize;
    (0..length)
        .map(|n| {
            let numerator = n as u128 * u128::from(from);
            let floor = (numerator / u128::from(to)) as i64;
            let position = numerator as f64 / f64::from(to);
            let weight = |k: i64| {
                let t = k as f64 - position;
                cutoff * sinc(cutoff * t) * blackman(t / half as f64)
            };
            let taps = floor - half + 1..=floor + half;
            let total: f64 = taps.clone().map(weight).sum();
            let heard: f64 = taps
                .filter(|k| *k >= 0 && (*k as usize) < samples.len())
                .map(|k| weight(k) * samples[k as usize])
                .sum();
            heard / total
        })
        .collect()
}

fn signal(frames: usize) -> Vec<f64> {
    let mut state = 12_345_u32;
    (0..frames)
        .map(|n| {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let noise = f64::from(state >> 8) / f64::from(1_u32 << 24) - 0.5;
            0.3 * (n as f64 * 0.05).sin() + 0.2 * noise
        })
        .collect()
}

fn resampled(dir: &Path, from: u32, to: u32, samples: &[f64], chunk: Option<usize>) -> Vec<f32> {
    let input = dir.join("in.tc");
    let payload: Vec<u8> = samples
        .iter()
        .flat_map(|sample| (*sample as f32).to_le_bytes())
        .collect();
    write_test_file(
        &input,
        &spec(from, 1, SampleFormat::F32),
        samples.len() as u64,
        &payload,
    );
    let options = AudioOptions {
        sample_rate: Some(to),
        ..AudioOptions::default()
    };
    let cancellation = ConversionCancellation::new();
    let decoder = TamperedDecoder::new(TestDecoder::open(&input));
    let mut decoder = match chunk {
        Some(frames) => decoder.tamper(Tamper::SmallChunks(frames)),
        None => decoder,
    };
    convert_audio(
        &AudioRequest {
            input: &input,
            output: &dir.join("out.tc"),
            options: &options,
            limits: &Default::default(),
            on_existing: OnExisting::Replace,
            cancellation: &cancellation,
        },
        &mut decoder,
        &mut TestEncoder::new(open_caps(LOSSLESS)),
        |_| {},
    )
    .unwrap();
    let (_, _, bytes) = read_test_file(&dir.join("out.tc"));
    bytes
        .as_chunks::<4>()
        .0
        .iter()
        .map(|word| f32::from_le_bytes(*word))
        .collect()
}

#[test]
fn every_output_sample_follows_a_direct_windowed_sinc_including_the_edges() {
    let samples = signal(3_000);
    for (from, to) in [
        (44_100, 48_000),
        (48_000, 16_000),
        (44_100, 22_050),
        (44_101, 48_000),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let output = resampled(dir.path(), from, to, &samples, None);
        let expected = reference(&samples, from, to);

        assert_eq!(output.len(), expected.len(), "{from} to {to}");
        let worst = output
            .iter()
            .zip(&expected)
            .map(|(got, want)| (f64::from(*got) - want).abs())
            .fold(0.0, f64::max);
        assert!(worst < 2e-6, "{from} to {to}: {worst}");
    }
}

#[test]
fn the_output_is_the_same_whatever_chunk_sizes_the_decoder_returns() {
    let samples = signal(3_000);
    for (from, to) in [(44_100, 48_000), (48_000, 32_000)] {
        let dir = tempfile::tempdir().unwrap();
        let whole = resampled(dir.path(), from, to, &samples, None);
        for chunk in [1, 333, 5_000] {
            let split = resampled(dir.path(), from, to, &samples, Some(chunk));
            assert_eq!(split, whole, "{from} to {to} in chunks of {chunk}");
        }
    }
}

#[test]
fn a_tone_near_the_input_nyquist_frequency_follows_the_reference_at_every_phase() {
    let samples: Vec<f64> = (0..4_000)
        .map(|n| 0.5 * (2.0 * PI * 0.4 * n as f64).sin())
        .collect();
    let dir = tempfile::tempdir().unwrap();
    let output = resampled(dir.path(), 44_101, 48_000, &samples, None);
    let expected = reference(&samples, 44_101, 48_000);

    assert_eq!(output.len(), expected.len());
    let worst = output
        .iter()
        .zip(&expected)
        .map(|(got, want)| (f64::from(*got) - want).abs())
        .fold(0.0, f64::max);
    assert!(worst < 3e-6, "{worst}");
}
