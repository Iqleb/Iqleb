use iqleb_core::audio::{convert_audio, AudioLimits, AudioOptions, AudioRequest, SampleFormat};
use iqleb_core::{ConversionCancellation, OnExisting};

use super::support::{names, spec, write_ramp, TamperedDecoder, TestDecoder, TestEncoder};

fn request<'a>(
    input: &'a std::path::Path,
    output: &'a std::path::Path,
    options: &'a AudioOptions,
    limits: &'a AudioLimits,
    cancellation: &'a ConversionCancellation,
) -> AudioRequest<'a> {
    AudioRequest {
        input,
        output,
        options,
        limits,
        on_existing: OnExisting::Replace,
        cancellation,
    }
}

#[test]
fn cancelling_after_the_first_chunk_stops_before_the_second_is_decoded() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("in.tc");
    let output = dir.path().join("out.tc");
    write_ramp(&input, &spec(48_000, 2, SampleFormat::S16), 300_000);
    let cancellation = ConversionCancellation::new();
    let mut decoder = TestDecoder::open(&input);
    let error = convert_audio(
        &request(
            &input,
            &output,
            &Default::default(),
            &Default::default(),
            &cancellation,
        ),
        &mut decoder,
        &mut TestEncoder::lossless(),
        |progress| {
            if progress.decoded_frames > 0 {
                cancellation.cancel();
            }
        },
    )
    .unwrap_err();

    assert_eq!(error.kind(), "cancelled");
    assert!(
        error
            .to_string()
            .contains("cancelled at the decode checkpoint"),
        "{error}"
    );
    assert_eq!(decoder.calls, 1);
    assert_eq!(names(dir.path()), ["in.tc"]);
}

#[test]
fn cancelling_before_the_start_decodes_nothing_and_creates_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("in.tc");
    write_ramp(&input, &spec(8_000, 1, SampleFormat::U8), 100);
    let cancellation = ConversionCancellation::new();
    cancellation.cancel();
    let mut decoder = TestDecoder::open(&input);
    let mut encoder = TestEncoder::lossless();
    let error = convert_audio(
        &request(
            &input,
            &dir.path().join("out.tc"),
            &Default::default(),
            &Default::default(),
            &cancellation,
        ),
        &mut decoder,
        &mut encoder,
        |_| {},
    )
    .unwrap_err();

    assert_eq!(error.kind(), "cancelled");
    assert_eq!(decoder.calls, 0);
    assert!(encoder.seen_spec.is_none());
    assert_eq!(names(dir.path()), ["in.tc"]);
}

#[test]
fn cancelling_at_the_commit_leaves_an_existing_destination_untouched() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("in.tc");
    let output = dir.path().join("out.tc");
    write_ramp(&input, &spec(8_000, 1, SampleFormat::S16), 1_000);
    std::fs::write(&output, b"keep me").unwrap();
    let cancellation = ConversionCancellation::new();
    let mut encoder = TestEncoder::lossless();
    encoder.cancel_in_finish = Some(cancellation.clone());
    let error = convert_audio(
        &request(
            &input,
            &output,
            &Default::default(),
            &Default::default(),
            &cancellation,
        ),
        &mut TestDecoder::open(&input),
        &mut encoder,
        |_| {},
    )
    .unwrap_err();

    assert_eq!(error.kind(), "cancelled");
    assert!(error.to_string().contains("commit checkpoint"), "{error}");
    assert_eq!(std::fs::read(&output).unwrap(), b"keep me");
    assert_eq!(names(dir.path()), ["in.tc", "out.tc"]);
}

#[test]
fn cancelling_while_a_chunk_is_decoded_stops_before_it_is_encoded() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("in.tc");
    write_ramp(&input, &spec(8_000, 1, SampleFormat::S16), 1_000);
    let cancellation = ConversionCancellation::new();
    let mut encoder = TestEncoder::lossless();
    let error = convert_audio(
        &request(
            &input,
            &dir.path().join("out.tc"),
            &Default::default(),
            &Default::default(),
            &cancellation,
        ),
        &mut TamperedDecoder::new(TestDecoder::open(&input)).cancel_on_first_call(&cancellation),
        &mut encoder,
        |_| {},
    )
    .unwrap_err();

    assert_eq!(error.kind(), "cancelled");
    assert!(error.to_string().contains("encode checkpoint"), "{error}");
    assert_eq!(encoder.chunks, 0);
    assert_eq!(names(dir.path()), ["in.tc"]);
}

#[test]
fn cancelling_while_the_decoder_advances_stops_before_any_audio_is_asked_for() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("in.tc");
    write_ramp(&input, &spec(8_000, 1, SampleFormat::U8), 100);
    let cancellation = ConversionCancellation::new();
    let mut decoder =
        TamperedDecoder::new(TestDecoder::open(&input)).cancel_on_advance(3, &cancellation);
    let error = convert_audio(
        &request(
            &input,
            &dir.path().join("out.tc"),
            &Default::default(),
            &Default::default(),
            &cancellation,
        ),
        &mut decoder,
        &mut TestEncoder::lossless(),
        |_| {},
    )
    .unwrap_err();

    assert_eq!(error.kind(), "cancelled");
    assert_eq!(decoder.advances, 3);
    assert_eq!(decoder.chunk_calls(), 0);
    assert_eq!(names(dir.path()), ["in.tc"]);
}
