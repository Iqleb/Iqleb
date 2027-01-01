use iqleb_core::audio::{
    convert_audio, AudioLimits, AudioOptions, AudioProgress, AudioRequest, SampleFormat,
};
use iqleb_core::{ConversionCancellation, OnExisting};

use super::support::{spec, write_ramp, TestDecoder, TestEncoder};

fn run(
    input: &std::path::Path,
    output: &std::path::Path,
    decoder: &mut TestDecoder,
) -> Vec<AudioProgress> {
    let cancellation = ConversionCancellation::new();
    let mut seen = Vec::new();
    convert_audio(
        &AudioRequest {
            input,
            output,
            options: &AudioOptions::default(),
            limits: &AudioLimits::default(),
            on_existing: OnExisting::Replace,
            cancellation: &cancellation,
        },
        decoder,
        &mut TestEncoder::lossless(),
        |progress| seen.push(progress),
    )
    .unwrap();
    seen
}

#[test]
fn progress_follows_decoded_duration_from_zero_to_the_declared_length() {
    let dir = tempfile::tempdir().unwrap();
    let source = spec(48_000, 2, SampleFormat::S16);
    let input = dir.path().join("in.tc");
    write_ramp(&input, &source, 480_000);
    let seen = run(
        &input,
        &dir.path().join("out.tc"),
        &mut TestDecoder::open(&input),
    );

    assert_eq!(seen.first().unwrap().decoded_frames, 0);
    assert_eq!(seen.last().unwrap().decoded_frames, 480_000);
    assert!(seen
        .windows(2)
        .all(|pair| pair[0].decoded_frames <= pair[1].decoded_frames));
    assert!(seen.len() > 10, "{} reports", seen.len());
    assert!(seen.len() <= 103, "{} reports", seen.len());
    let last = seen.last().unwrap();
    assert_eq!(last.total_frames, Some(480_000));
    assert_eq!(last.fraction(), Some(1.0));
    assert_eq!(seen.first().unwrap().fraction(), Some(0.0));
}

#[test]
fn an_undeclared_length_reports_each_decoded_second_without_a_fraction() {
    let dir = tempfile::tempdir().unwrap();
    let source = spec(8_000, 1, SampleFormat::S16);
    let input = dir.path().join("in.tc");
    let payload_frames = 80_000;
    let mut decoder = {
        write_ramp(&input, &source, payload_frames);
        let mut decoder = TestDecoder::open(&input);
        decoder.declare(None);
        decoder
    };
    let seen = run(&input, &dir.path().join("out.tc"), &mut decoder);

    assert!(seen.iter().all(|progress| progress.total_frames.is_none()));
    assert!(seen.iter().all(|progress| progress.fraction().is_none()));
    assert_eq!(seen.last().unwrap().decoded_frames, 80_000);
    assert!(seen.len() >= 3);
}

#[test]
fn a_declared_length_of_zero_has_no_fraction() {
    let progress = AudioProgress {
        decoded_frames: 0,
        total_frames: Some(0),
        sample_rate: 8_000,
    };
    assert_eq!(progress.fraction(), None);
}
