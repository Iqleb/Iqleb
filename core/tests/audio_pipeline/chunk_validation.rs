use crate::common::error_fields::tag;
use iqleb_core::audio::{convert_audio, AudioError, AudioRequest, SampleFormat};
use iqleb_core::{ConversionCancellation, OnExisting};

use super::support::{names, spec, write_ramp, Tamper, TamperedDecoder, TestDecoder, TestEncoder};

fn convert_tampered(tamper: Tamper) -> (AudioError, Vec<String>) {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("in.tc");
    write_ramp(&input, &spec(8_000, 2, SampleFormat::S16), 40_000);
    let cancellation = ConversionCancellation::new();
    let error = convert_audio(
        &AudioRequest {
            input: &input,
            output: &dir.path().join("out.tc"),
            options: &Default::default(),
            limits: &Default::default(),
            on_existing: OnExisting::Replace,
            cancellation: &cancellation,
        },
        &mut TamperedDecoder::new(TestDecoder::open(&input)).tamper(tamper),
        &mut TestEncoder::lossless(),
        |_| {},
    )
    .unwrap_err();
    (error, names(dir.path()))
}

#[test]
fn a_chunk_in_another_layout_than_the_declared_stream_is_refused_and_publishes_nothing() {
    let (error, files) = convert_tampered(Tamper::WrongChannels);
    assert!(
        error
            .to_string()
            .contains("does not match the stream it declared"),
        "{error}"
    );
    assert_eq!(files, ["in.tc"]);
    let AudioError::Engine(error) = error else {
        panic!("not an engine refusal: {error}");
    };
    assert_eq!(tag(&error).as_deref(), Some("media-refused"), "{error}");
}

#[test]
fn a_chunk_larger_than_asked_is_refused_and_publishes_nothing() {
    let (error, files) = convert_tampered(Tamper::TooManyFrames);
    assert!(
        error
            .to_string()
            .contains("does not match the stream it declared"),
        "{error}"
    );
    assert_eq!(files, ["in.tc"]);
}
