use std::cell::Cell;

use iqleb_core::audio::{
    convert_audio, open_wav, AudioError, AudioLimits, AudioOptions, AudioReport, AudioRequest,
    WavEncoder,
};
use iqleb_core::{ConversionCancellation, OnExisting, OutputFormat};

use super::support::{convert_cancelled_midway, names, run, run_cancelled, signal, wav, Depth};

#[test]
fn a_cancellation_before_the_start_publishes_nothing_and_keeps_the_destination() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("a.wav");
    std::fs::write(
        &input,
        wav(44_100, 2, Depth::S16, &signal(Depth::S16, 2, 4_000)),
    )
    .unwrap();
    let output = dir.path().join("a.flac");
    std::fs::write(&output, b"original").unwrap();
    let cancellation = ConversionCancellation::new();
    cancellation.cancel();
    let error = run_cancelled(&input, &output, OutputFormat::Flac, &cancellation).unwrap_err();
    assert_eq!(error.kind(), "cancelled");
    assert_eq!(std::fs::read(&output).unwrap(), b"original");
    assert_eq!(names(dir.path()), ["a.flac", "a.wav"]);
}

#[test]
fn a_cancellation_between_chunks_removes_the_staged_output() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("a.wav");
    std::fs::write(
        &input,
        wav(44_100, 1, Depth::S16, &signal(Depth::S16, 1, 400_000)),
    )
    .unwrap();
    let output = dir.path().join("a.flac");
    let error = convert_cancelled_midway(&input, &output, OutputFormat::Flac).unwrap_err();
    assert_eq!(error.kind(), "cancelled");
    assert!(!output.exists());
    assert_eq!(names(dir.path()), ["a.wav"]);
}

#[test]
fn a_converted_file_reports_progress_up_to_its_full_size() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("a.wav");
    std::fs::write(
        &input,
        wav(44_100, 1, Depth::S16, &signal(Depth::S16, 1, 300_000)),
    )
    .unwrap();
    let seen = Cell::new((0_u64, 0_usize));
    let report = iqleb_core::convert(
        &input,
        &dir.path().join("a.aiff"),
        &super::support::options(OutputFormat::Aiff),
        |progress| {
            let (last, calls) = seen.get();
            assert!(progress.bytes_read.unwrap() >= last);
            seen.set((progress.bytes_read.unwrap(), calls + 1));
        },
    )
    .unwrap();
    assert!(seen.get().1 >= 3);
    assert_eq!(seen.get().0, report.input_bytes);
}

fn attempt(
    limits: AudioLimits,
    input: &std::path::Path,
    output: &std::path::Path,
) -> Result<AudioReport, AudioError> {
    let mut decoder = open_wav(input).unwrap();
    let mut encoder = WavEncoder::default();
    let cancellation = ConversionCancellation::new();
    let request = AudioRequest {
        input,
        output,
        options: &AudioOptions::default(),
        limits: &limits,
        on_existing: OnExisting::Replace,
        cancellation: &cancellation,
    };
    convert_audio(&request, &mut decoder, &mut encoder, |_| {})
}

#[test]
fn the_duration_and_sample_limits_apply_to_the_declared_stream() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("a.wav");
    std::fs::write(
        &input,
        wav(8_000, 2, Depth::S16, &signal(Depth::S16, 2, 16_000)),
    )
    .unwrap();
    let output = dir.path().join("b.wav");
    let error = attempt(
        AudioLimits {
            max_duration_seconds: 1,
            ..AudioLimits::default()
        },
        &input,
        &output,
    )
    .unwrap_err();
    assert_eq!(error.kind(), "audio-duration-limit");
    let error = attempt(
        AudioLimits {
            max_total_samples: 31_999,
            ..AudioLimits::default()
        },
        &input,
        &output,
    )
    .unwrap_err();
    assert_eq!(error.kind(), "audio-sample-limit");
    assert!(!output.exists());
}

#[test]
fn the_exact_limit_converts() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("a.wav");
    std::fs::write(
        &input,
        wav(8_000, 2, Depth::S16, &signal(Depth::S16, 2, 16_000)),
    )
    .unwrap();
    let output = dir.path().join("b.wav");
    let limits = AudioLimits {
        max_duration_seconds: 2,
        max_total_samples: 32_000,
        ..AudioLimits::default()
    };
    assert!(attempt(limits, &input, &output).is_ok());
}

#[test]
fn too_many_channels_are_refused_with_the_audio_wording() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("a.wav");
    std::fs::write(
        &input,
        wav(8_000, 33, Depth::S16, &signal(Depth::S16, 33, 100)),
    )
    .unwrap();
    let output = dir.path().join("a.aiff");
    let error = run(&input, &output, OutputFormat::Aiff).unwrap_err();
    assert_eq!(error.kind(), "audio-refused");
    assert!(
        error
            .to_string()
            .contains("33 channels, above the 32 Iqleb converts"),
        "{error}"
    );
    assert!(!output.exists());
}
