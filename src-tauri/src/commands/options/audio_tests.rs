use super::*;
use iqleb_core::audio::AuEncoding;

fn audio(json: &str) -> Result<AudioOptions, AppError> {
    serde_json::from_str::<AudioArgs>(json)
        .unwrap()
        .into_options()
}

#[test]
fn audio_args_deserialize_from_what_the_webview_sends() {
    let options =
        audio(r#"{"sampleRate":48000,"channels":1,"flacLevel":8,"quality":"high"}"#).unwrap();
    assert_eq!(options.sample_rate, Some(48_000));
    assert_eq!(options.channels, Some(1));
    assert_eq!(options.flac_level, FlacLevel::new(8));
    assert_eq!(options.quality, Some(Quality::Preset(QualityPreset::High)));
}

#[test]
fn absent_or_null_audio_args_preserve_the_source() {
    assert_eq!(audio("{}").unwrap(), AudioOptions::default());
    assert_eq!(
        audio(r#"{"sampleRate":null,"channels":null,"flacLevel":null,"quality":""}"#).unwrap(),
        AudioOptions::default()
    );
}

#[test]
fn audio_args_outside_the_engines_range_are_rejected() {
    assert!(audio(r#"{"flacLevel":9}"#).is_err());
    assert!(audio(r#"{"quality":"best"}"#).is_err());
}

#[test]
fn au_encoding_maps_each_choice_the_core_accepts() {
    for (token, expected) in [
        ("pcm", AuEncoding::Pcm),
        ("mulaw", AuEncoding::MuLaw),
        ("alaw", AuEncoding::ALaw),
    ] {
        let options = audio(&format!(r#"{{"auEncoding":"{token}"}}"#)).unwrap();
        assert_eq!(options.au_encoding, Some(expected));
    }
}

#[test]
fn an_absent_or_empty_au_encoding_leaves_the_core_default() {
    assert_eq!(audio("{}").unwrap().au_encoding, None);
    assert_eq!(audio(r#"{"auEncoding":null}"#).unwrap().au_encoding, None);
    assert_eq!(audio(r#"{"auEncoding":""}"#).unwrap().au_encoding, None);
}

#[test]
fn an_unsupported_au_encoding_is_refused() {
    for token in ["ulaw", "MULAW", "adpcm", "g722"] {
        let error = audio(&format!(r#"{{"auEncoding":"{token}"}}"#)).unwrap_err();
        assert_eq!(error.kind, "internal");
        assert!(error.message.contains(token), "{}", error.message);
    }
}
