use iqleb_core::audio::{convert_audio, AudioLimits, AudioOptions, AudioRequest, SampleFormat};
use iqleb_core::{ConversionCancellation, OnExisting};

use super::support::{
    convert_plain, convert_with, names, read_test_file, spec, write_ramp, write_test_file,
    TestDecoder, TestEncoder,
};

fn source(dir: &std::path::Path, frames: u64) -> std::path::PathBuf {
    let input = dir.join("in.tc");
    write_ramp(&input, &spec(48_000, 2, SampleFormat::S16), frames);
    input
}

#[test]
fn the_output_appears_only_at_the_commit_from_a_staged_file() {
    let dir = tempfile::tempdir().unwrap();
    let input = source(dir.path(), 200_000);
    let output = dir.path().join("out.tc");
    let cancellation = ConversionCancellation::new();
    let mut staged_seen = false;
    convert_audio(
        &AudioRequest {
            input: &input,
            output: &output,
            options: &AudioOptions::default(),
            limits: &AudioLimits::default(),
            on_existing: OnExisting::Replace,
            cancellation: &cancellation,
        },
        &mut TestDecoder::open(&input),
        &mut TestEncoder::lossless(),
        |progress| {
            if progress.decoded_frames > 0 && progress.decoded_frames < 200_000 {
                assert!(!output.exists());
                staged_seen |= names(dir.path())
                    .iter()
                    .any(|name| name.ends_with(".iqleb-tmp"));
            }
        },
    )
    .unwrap();

    assert!(staged_seen);
    assert_eq!(names(dir.path()), ["in.tc", "out.tc"]);
}

#[test]
fn an_encoder_failure_publishes_nothing_and_leaves_no_staging_file() {
    let dir = tempfile::tempdir().unwrap();
    let input = source(dir.path(), 200_000);
    let output = dir.path().join("out.tc");
    std::fs::write(&output, b"keep me").unwrap();
    let mut encoder = TestEncoder::lossless();
    encoder.fail_after_chunks = Some(2);
    let error = convert_plain(&input, &output, &mut encoder).unwrap_err();

    assert_eq!(error.kind(), "write-failed");
    assert_eq!(std::fs::read(&output).unwrap(), b"keep me");
    assert_eq!(names(dir.path()), ["in.tc", "out.tc"]);
}

#[test]
fn a_decoder_failure_midway_is_a_read_failure_and_publishes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let input = source(dir.path(), 200_000);
    let output = dir.path().join("out.tc");
    let mut decoder = TestDecoder::open(&input);
    decoder.fail_after_calls = Some(2);
    let error = super::support::convert_with(
        &input,
        &output,
        &mut decoder,
        &mut TestEncoder::lossless(),
        &Default::default(),
        &Default::default(),
    )
    .unwrap_err();

    assert_eq!(error.kind(), "read-failed");
    assert!(
        error.to_string().contains("the test stream is damaged"),
        "{error}"
    );
    assert_eq!(names(dir.path()), ["in.tc"]);
}

#[test]
fn a_successful_conversion_replaces_an_existing_destination() {
    let dir = tempfile::tempdir().unwrap();
    let input = source(dir.path(), 1_000);
    let output = dir.path().join("out.tc");
    std::fs::write(&output, b"old").unwrap();
    convert_plain(&input, &output, &mut TestEncoder::lossless()).unwrap();

    assert_eq!(read_test_file(&output).1, 1_000);
}

#[test]
fn preserving_refuses_to_replace_an_existing_destination() {
    let dir = tempfile::tempdir().unwrap();
    let input = source(dir.path(), 1_000);
    let output = dir.path().join("out.tc");
    std::fs::write(&output, b"old").unwrap();
    let cancellation = ConversionCancellation::new();
    let error = convert_audio(
        &AudioRequest {
            input: &input,
            output: &output,
            options: &AudioOptions::default(),
            limits: &AudioLimits::default(),
            on_existing: OnExisting::Preserve,
            cancellation: &cancellation,
        },
        &mut TestDecoder::open(&input),
        &mut TestEncoder::lossless(),
        |_| {},
    )
    .unwrap_err();

    assert!(error.to_string().contains("out.tc"), "{error}");
    assert_eq!(std::fs::read(&output).unwrap(), b"old");
    assert_eq!(names(dir.path()), ["in.tc", "out.tc"]);
}

#[test]
fn converting_a_file_onto_itself_is_refused_before_anything_is_read() {
    let dir = tempfile::tempdir().unwrap();
    let input = source(dir.path(), 1_000);
    let before = std::fs::read(&input).unwrap();
    let mut decoder = TestDecoder::open(&input);
    let error = super::support::convert_with(
        &input,
        &input,
        &mut decoder,
        &mut TestEncoder::lossless(),
        &Default::default(),
        &Default::default(),
    )
    .unwrap_err();

    assert_eq!(error.kind(), "output-is-input");
    assert_eq!(decoder.calls, 0);
    assert_eq!(std::fs::read(&input).unwrap(), before);
}

#[test]
fn a_stream_with_no_audio_is_an_empty_input_and_publishes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("in.tc");
    write_test_file(&input, &spec(8_000, 1, SampleFormat::S16), 0, &[]);
    let error = convert_plain(
        &input,
        &dir.path().join("out.tc"),
        &mut TestEncoder::lossless(),
    )
    .unwrap_err();

    assert_eq!(error.kind(), "empty-input");
    assert_eq!(names(dir.path()), ["in.tc"]);
}

#[test]
fn an_output_that_is_a_directory_is_refused_before_decoding() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("in.tc");
    write_ramp(&input, &spec(8_000, 1, SampleFormat::S16), 100);
    let output = dir.path().join("out.tc");
    std::fs::create_dir(&output).unwrap();
    let mut decoder = TestDecoder::open(&input);
    convert_with(
        &input,
        &output,
        &mut decoder,
        &mut TestEncoder::lossless(),
        &AudioOptions::default(),
        &AudioLimits::default(),
    )
    .unwrap_err();

    assert_eq!(decoder.calls, 0);
}
