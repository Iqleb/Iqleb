use iqleb_core::{IqlebError, OutputFormat};

use super::support::*;

fn refused(name: &str, to: OutputFormat, stream: Option<usize>) -> IqlebError {
    let done = extract_stream(name, to, stream);
    let error = done.result.unwrap_err();
    assert!(!done.output.exists(), "{name} to {to:?}");
    error
}

fn has_refusal(error: &IqlebError, wanted: &str) -> bool {
    matches!(error, IqlebError::VideoRefused { refusal, .. } if *refusal == wanted)
}

#[test]
fn aac_is_refused_by_name_for_every_target_but_m4a() {
    for to in [
        OutputFormat::Wav,
        OutputFormat::Aiff,
        OutputFormat::Flac,
        OutputFormat::Caf,
        OutputFormat::Au,
    ] {
        let error = refused("mp4-h264-aac.mp4", to, None);
        assert!(error.to_string().contains("AAC"), "{to:?}: {error}");
        assert!(
            has_refusal(&error, "video-codec-not-carried"),
            "{to:?}: {error:?}"
        );
    }
}

#[test]
fn opus_is_refused_by_name() {
    for to in [OutputFormat::M4a, OutputFormat::Wav, OutputFormat::Flac] {
        let error = refused("mp4-h264-opus.mp4", to, None);
        assert!(error.to_string().contains("Opus"), "{to:?}: {error}");
        assert!(
            has_refusal(&error, "video-audio-codec-unavailable"),
            "{to:?}: {error:?}"
        );
    }
}

#[test]
fn an_index_past_the_last_stream_is_refused_before_output() {
    let message = refused("mkv-h264-flac.mkv", OutputFormat::Flac, Some(99)).to_string();
    assert!(message.contains("no stream 99"), "{message}");
}

#[test]
fn a_video_stream_index_is_refused_as_the_wrong_kind() {
    let message = refused("mkv-h264-flac.mkv", OutputFormat::Flac, Some(0)).to_string();
    assert!(
        message.contains("not a audio stream") || message.contains("audio"),
        "{message}"
    );
}

#[test]
fn a_change_of_rate_cannot_apply_to_copied_aac() {
    let dir = tempfile::tempdir().unwrap();
    let output = dir.path().join("out.m4a");
    let options = iqleb_core::ConvertOptions {
        to: OutputFormat::M4a,
        audio: iqleb_core::audio::AudioOptions {
            sample_rate: Some(22_050),
            ..Default::default()
        },
        ..Default::default()
    };
    let error =
        iqleb_core::convert(&fixture("mp4-h264-aac.mp4"), &output, &options, |_| {}).unwrap_err();
    assert!(error.to_string().contains("AAC"), "{error}");
    assert!(error.to_string().contains("cannot apply"), "{error}");
    assert!(
        has_refusal(&error, "video-audio-reencode-unavailable"),
        "{error:?}"
    );
    assert!(!output.exists());
}

#[test]
fn a_loss_found_before_decoding_names_the_file_that_was_asked_for() {
    let mut bytes = std::fs::read(fixture("mkv-vp9-opus-chapters.mkv")).unwrap();
    let codec = bytes.windows(6).position(|name| name == b"A_OPUS").unwrap();
    bytes[codec..codec + 6].copy_from_slice(b"A_FLAC");
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("film.mkv");
    std::fs::write(&input, bytes).unwrap();
    let output = dir.path().join("out.wav");
    let options = iqleb_core::ConvertOptions {
        to: OutputFormat::Wav,
        fail_on_loss: true,
        ..Default::default()
    };
    let error = iqleb_core::convert(&input, &output, &options, |_| {}).unwrap_err();
    assert!(
        error
            .to_string()
            .starts_with(&format!("Refusing to write '{}'", output.display())),
        "{error}"
    );
}
