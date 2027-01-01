use iqleb_core::audio::{
    AudioOptions, EncoderCaps, Quality, QualityPreset, QualitySupport, SampleFormat, SampleRates,
};

use super::support::{
    convert_with, names, open_caps, spec, write_ramp, TestDecoder, TestEncoder, LOSSY,
};

fn attempt(
    dir: &std::path::Path,
    caps: EncoderCaps,
    options: AudioOptions,
) -> (
    Result<iqleb_core::audio::AudioReport, iqleb_core::audio::AudioError>,
    TestEncoder,
    usize,
) {
    let input = dir.join("in.tc");
    write_ramp(&input, &spec(44_100, 1, SampleFormat::S16), 100);
    let mut decoder = TestDecoder::open(&input);
    let mut encoder = TestEncoder::new(caps);
    let result = convert_with(
        &input,
        &dir.join("out.tc"),
        &mut decoder,
        &mut encoder,
        &options,
        &Default::default(),
    );
    (result, encoder, decoder.calls)
}

fn quality_caps(presets: bool, bitrate: Option<(u32, u32)>) -> EncoderCaps {
    EncoderCaps {
        quality: QualitySupport {
            presets,
            bitrate_kbps: bitrate,
        },
        ..open_caps(LOSSY)
    }
}

fn with_quality(quality: Quality) -> AudioOptions {
    AudioOptions {
        quality: Some(quality),
        ..AudioOptions::default()
    }
}

#[test]
fn a_codec_without_a_quality_setting_refuses_a_preset_and_a_bitrate() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("out.tc");
    let (result, _, calls) = attempt(
        dir.path(),
        open_caps(LOSSY),
        with_quality(Quality::Preset(QualityPreset::High)),
    );
    let error = result.unwrap_err();
    assert_eq!(error.kind(), "audio-quality-unsupported");
    assert_eq!(
        error.to_string(),
        format!(
            "Cannot write '{}': TESTLOSSY has no quality preset setting. Remove it, or choose a codec that has one.",
            out.display()
        )
    );
    assert_eq!(calls, 0);

    let (result, _, _) = attempt(
        dir.path(),
        quality_caps(true, None),
        with_quality(Quality::Bitrate(128)),
    );
    assert_eq!(
        result.unwrap_err().to_string(),
        format!(
            "Cannot write '{}': TESTLOSSY has no bitrate setting. Remove it, or choose a codec that has one.",
            out.display()
        )
    );
    assert_eq!(names(dir.path()), ["in.tc"]);
}

#[test]
fn a_bitrate_outside_the_codec_range_is_refused_and_the_edges_convert() {
    let dir = tempfile::tempdir().unwrap();
    let caps = quality_caps(false, Some((32, 320)));
    for kbps in [8, 321] {
        let (result, _, calls) = attempt(dir.path(), caps, with_quality(Quality::Bitrate(kbps)));
        let error = result.unwrap_err();
        assert_eq!(error.kind(), "audio-bitrate-range");
        assert_eq!(
            error.to_string(),
            format!(
                "Cannot write '{}': a bitrate of {kbps} kbps is outside the 32 to 320 kbps its codec accepts.",
                dir.path().join("out.tc").display()
            )
        );
        assert_eq!(calls, 0);
    }
    for kbps in [32, 320] {
        let (result, encoder, _) = attempt(dir.path(), caps, with_quality(Quality::Bitrate(kbps)));
        assert!(result.is_ok());
        assert_eq!(encoder.seen_quality, Some(Quality::Bitrate(kbps)));
    }
}

#[test]
fn a_supported_preset_reaches_the_encoder() {
    let dir = tempfile::tempdir().unwrap();
    let (result, encoder, _) = attempt(
        dir.path(),
        quality_caps(true, None),
        with_quality(Quality::Preset(QualityPreset::Balanced)),
    );

    assert!(result.is_ok());
    assert_eq!(
        encoder.seen_quality,
        Some(Quality::Preset(QualityPreset::Balanced))
    );
}

#[test]
fn a_requested_rate_the_target_cannot_hold_is_refused_with_what_it_holds() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("out.tc");
    let options = AudioOptions {
        sample_rate: Some(44_100),
        ..AudioOptions::default()
    };
    let list = EncoderCaps {
        sample_rates: SampleRates::OneOf(&[8_000, 16_000]),
        ..open_caps(LOSSY)
    };
    let (result, _, calls) = attempt(dir.path(), list, options);
    let error = result.unwrap_err();
    assert_eq!(error.kind(), "audio-target-sample-rate");
    assert_eq!(
        error.to_string(),
        format!(
            "Cannot write '{}': TESTLOSSY cannot hold 44,100 Hz; it holds 8000, 16000 Hz.",
            out.display()
        )
    );
    assert_eq!(calls, 0);

    let range = EncoderCaps {
        sample_rates: SampleRates::Between(8_000, 32_000),
        ..open_caps(LOSSY)
    };
    let (result, _, _) = attempt(dir.path(), range, options);
    assert_eq!(
        result.unwrap_err().to_string(),
        format!(
            "Cannot write '{}': TESTLOSSY cannot hold 44,100 Hz; it holds 8000 to 32000 Hz.",
            out.display()
        )
    );
    assert_eq!(names(dir.path()), ["in.tc"]);
}

#[test]
fn a_listed_rate_equal_to_the_source_is_kept_and_a_higher_one_is_chosen_only_above_it() {
    let rates = SampleRates::OneOf(&[44_100, 48_000]);
    assert_eq!(rates.nearest(44_100), 44_100);
    assert_eq!(rates.nearest(44_101), 48_000);
    assert_eq!(rates.nearest(96_000), 48_000);
}
