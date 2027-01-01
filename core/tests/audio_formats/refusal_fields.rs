use crate::common::error_fields::required_field as field;
use iqleb_core::audio::Refusal;
use iqleb_core::{IqlebError, OutputFormat};

use super::support::{run, signal, wav, Depth};

#[test]
fn a_refused_rate_carries_the_numbers_its_wording_needs() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("a.wav");
    std::fs::write(&input, wav(500, 1, Depth::S16, &signal(Depth::S16, 1, 100))).unwrap();
    let output = dir.path().join("a.flac");
    let error = run(&input, &output, OutputFormat::Flac).unwrap_err();
    assert_eq!(error.kind(), "audio-refused");
    assert!(!output.exists());
    let fields = error.fields();
    assert_eq!(field(&fields, "refusal"), "audio-sample-rate");
    assert_eq!(field(&fields, "rate"), "500");
    assert_eq!(field(&fields, "path"), input.to_string_lossy());
    assert!(field(&fields, "message").contains("500 Hz"));
    assert!(
        field(&fields, "min").parse::<u32>().unwrap()
            < field(&fields, "max").parse::<u32>().unwrap()
    );
}

#[test]
fn every_refusal_names_its_parameters_and_keeps_the_sentence() {
    let refusals = [
        Refusal::SampleRate {
            path: "p".into(),
            rate: 1,
        },
        Refusal::Duration {
            path: "p".into(),
            seconds: 7_200,
            limit_seconds: 3_600,
        },
        Refusal::TotalSamples {
            path: "p".into(),
            samples: 9,
            limit: 8,
        },
        Refusal::Channels {
            path: "p".into(),
            channels: 33,
            limit: 32,
        },
        Refusal::TagBytes {
            path: "p".into(),
            bytes: 2_097_152,
            limit: 1_048_576,
        },
        Refusal::ArtBytes {
            path: "p".into(),
            bytes: 2_097_152,
            limit: 1_048_576,
        },
        Refusal::OutputBytes {
            path: "p".into(),
            bytes: 2_097_152,
            limit: 1_048_576,
        },
        Refusal::Memory {
            path: "p".into(),
            bytes: 2_097_152,
            budget: 1_048_576,
        },
        Refusal::QualityUnsupported {
            output: "o".into(),
            codec: "WAV",
            setting: "level",
        },
        Refusal::BitrateRange {
            output: "o".into(),
            kbps: 9,
            min: 1,
            max: 2,
        },
        Refusal::TargetSampleRate {
            output: "o".into(),
            codec: "MP3",
            rate: 9,
            held: "1 Hz".into(),
        },
        Refusal::TargetChannels {
            output: "o".into(),
            codec: "MP3",
            from: 6,
            to: 2,
        },
    ];
    for refusal in refusals {
        let kind = refusal.kind();
        let sentence = refusal.to_string();
        let error = IqlebError::from(iqleb_core::audio::AudioError::Refused(refusal));
        let fields = error.fields();
        assert_eq!(error.kind(), "audio-refused", "{kind}");
        assert_eq!(field(&fields, "refusal"), kind);
        assert_eq!(field(&fields, "message"), sentence);
        assert!(fields.len() >= 4, "{kind}: {fields:?}");
    }
}

#[test]
fn a_fidelity_refusal_is_the_shared_fidelity_loss_error() {
    let error = IqlebError::from(iqleb_core::audio::AudioError::Refused(
        Refusal::FidelityLoss {
            output: "o".into(),
            kinds: "audio-lossy-encode".into(),
        },
    ));
    let fields = error.fields();
    assert_eq!(error.kind(), "fidelity-loss");
    assert_eq!(field(&fields, "kinds"), "audioLossyEncode");
}
