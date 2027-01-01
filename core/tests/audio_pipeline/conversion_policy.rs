use std::path::Path;

use iqleb_core::audio::{
    AudioError, AudioLimits, AudioNote, AudioOptions, AudioReport, AudioTags, ChannelLayout,
    CoverArt, EncoderCaps, NumberOf, PcmSpec, SampleFormat, SampleRates, TagContainer, TagField,
};

use super::support::{
    convert_with, names, open_caps, ramp_payload, read_test_file, spec, write_test_file,
    TestDecoder, TestEncoder, LOSSLESS, LOSSY,
};

struct Outcome {
    dir: tempfile::TempDir,
    result: Result<AudioReport, AudioError>,
    seen_tags: Option<AudioTags>,
    calls: usize,
}

impl Outcome {
    fn output(&self) -> (PcmSpec, u64, Vec<u8>) {
        read_test_file(&self.dir.path().join("out.tc"))
    }

    fn assert_refused_before_decoding(&self, kind: &str, text: &str) {
        let error = self.result.as_ref().unwrap_err();
        assert_eq!(error.kind(), kind);
        let output = self.dir.path().join("out.tc");
        assert_eq!(
            error.to_string(),
            text.replace("OUTPUT", &output.display().to_string())
        );
        assert_eq!(self.calls, 0);
        assert_eq!(names(self.dir.path()), ["in.tc"]);
    }
}

fn converted_from(
    spec: &PcmSpec,
    payload: &[u8],
    open: impl FnOnce(&Path) -> TestDecoder,
    caps: EncoderCaps,
    options: AudioOptions,
) -> Outcome {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("in.tc");
    let frames = (payload.len() / spec.frame_bytes()) as u64;
    write_test_file(&input, spec, frames, payload);
    let mut decoder = open(&input);
    let mut encoder = TestEncoder::new(caps);
    let result = convert_with(
        &input,
        &dir.path().join("out.tc"),
        &mut decoder,
        &mut encoder,
        &options,
        &AudioLimits::default(),
    );
    Outcome {
        dir,
        result,
        seen_tags: encoder.seen_tags,
        calls: decoder.calls,
    }
}

fn converted(spec: &PcmSpec, frames: u64, caps: EncoderCaps, options: AudioOptions) -> Outcome {
    converted_from(
        spec,
        &ramp_payload(spec, frames),
        TestDecoder::open,
        caps,
        options,
    )
}

fn s16(samples: &[i16]) -> Vec<u8> {
    samples
        .iter()
        .flat_map(|sample| sample.to_le_bytes())
        .collect()
}

fn f32s(samples: &[f32]) -> Vec<u8> {
    samples
        .iter()
        .flat_map(|sample| sample.to_le_bytes())
        .collect()
}

#[test]
fn a_target_that_cannot_hold_the_source_rate_takes_the_nearest_rate_and_says_so() {
    let outcome = converted(
        &spec(44_100, 1, SampleFormat::S16),
        44_100,
        EncoderCaps {
            sample_rates: SampleRates::OneOf(&[8_000, 16_000, 48_000]),
            ..open_caps(LOSSLESS)
        },
        AudioOptions::default(),
    );
    let report = outcome.result.as_ref().unwrap();

    assert_eq!(report.output.sample_rate, 48_000);
    assert_eq!(report.frames_out, 48_000);
    assert_eq!(
        report.notes,
        [AudioNote::Resampled {
            from: 44_100,
            to: 48_000,
            requested: false,
            codec: "TESTPCM"
        }]
    );
    assert_eq!(
        report.notes[0].text(),
        "Resampled from 44100 Hz to 48000 Hz because TESTPCM cannot hold 44100 Hz."
    );
    let (written, declared, payload) = outcome.output();
    assert_eq!(written.sample_rate, 48_000);
    assert_eq!(declared, 48_000);
    assert_eq!(payload.len(), 48_000 * 2);
}

#[test]
fn a_source_above_every_held_rate_takes_the_highest() {
    let outcome = converted(
        &spec(96_000, 1, SampleFormat::S16),
        9_600,
        EncoderCaps {
            sample_rates: SampleRates::Between(8_000, 48_000),
            ..open_caps(LOSSLESS)
        },
        AudioOptions::default(),
    );
    let report = outcome.result.as_ref().unwrap();

    assert_eq!(report.output.sample_rate, 48_000);
    assert_eq!(report.frames_out, 4_800);
}

#[test]
fn a_requested_sample_rate_resamples_and_is_reported_as_requested() {
    let outcome = converted(
        &spec(44_100, 1, SampleFormat::S16),
        44_100,
        open_caps(LOSSLESS),
        AudioOptions {
            sample_rate: Some(22_050),
            ..AudioOptions::default()
        },
    );
    let report = outcome.result.as_ref().unwrap();

    assert_eq!(report.frames_out, 22_050);
    assert_eq!(
        report.notes[0].text(),
        "Resampled from 44100 Hz to 22050 Hz as requested."
    );
    assert!(report.notes[0].is_loss());
}

#[test]
fn a_frame_count_that_does_not_divide_evenly_rounds_up() {
    let outcome = converted(
        &spec(44_100, 1, SampleFormat::S16),
        1_001,
        open_caps(LOSSLESS),
        AudioOptions {
            sample_rate: Some(22_050),
            ..AudioOptions::default()
        },
    );
    let report = outcome.result.as_ref().unwrap();

    assert_eq!(report.frames_out, 501);
}

#[test]
fn mono_becomes_stereo_by_duplicating_each_sample() {
    let outcome = converted_from(
        &spec(8_000, 1, SampleFormat::S16),
        &s16(&[100, -200, 32_767]),
        TestDecoder::open,
        open_caps(LOSSLESS),
        AudioOptions {
            channels: Some(2),
            ..AudioOptions::default()
        },
    );
    let report = outcome.result.as_ref().unwrap();

    assert_eq!(
        outcome.output().2,
        s16(&[100, 100, -200, -200, 32_767, 32_767])
    );
    assert_eq!(
        report.notes[0].text(),
        "Duplicated mono into stereo as requested."
    );
    assert!(!report.notes[0].is_loss());
    assert_eq!(report.output.layout, ChannelLayout::STEREO);
}

#[test]
fn stereo_becomes_mono_by_averaging_and_rounding_halves_away_from_zero() {
    let outcome = converted_from(
        &spec(8_000, 2, SampleFormat::S16),
        &s16(&[100, 300, -100, -300, 1, 2, -1, -2]),
        TestDecoder::open,
        open_caps(LOSSLESS),
        AudioOptions {
            channels: Some(1),
            ..AudioOptions::default()
        },
    );
    let report = outcome.result.as_ref().unwrap();

    assert_eq!(outcome.output().2, s16(&[200, -200, 2, -2]));
    assert_eq!(
        report.notes[0].text(),
        "Mixed stereo down to mono as requested."
    );
    assert!(report.notes[0].is_loss());
}

#[test]
fn a_target_that_holds_fewer_channels_mixes_down_and_says_why() {
    let outcome = converted(
        &spec(8_000, 2, SampleFormat::S16),
        100,
        EncoderCaps {
            max_channels: 1,
            ..open_caps(LOSSLESS)
        },
        AudioOptions::default(),
    );
    let report = outcome.result.as_ref().unwrap();

    assert_eq!(
        report.notes[0].text(),
        "Mixed stereo down to mono because TESTPCM cannot hold stereo."
    );
}

#[test]
fn channel_counts_other_than_mono_and_stereo_are_never_mixed() {
    let six = spec(48_000, 6, SampleFormat::S16);
    let two = EncoderCaps {
        max_channels: 2,
        ..open_caps(LOSSLESS)
    };
    let outcome = converted(&six, 100, two, AudioOptions::default());
    outcome.assert_refused_before_decoding(
        "audio-target-channels",
        "Cannot write 'OUTPUT': Iqleb cannot turn 6 channels into 2, or TESTPCM cannot hold 2. Mono and stereo convert into each other; keep other channel counts as they are.",
    );

    for wanted in [0, 3, 9] {
        let options = AudioOptions {
            channels: Some(wanted),
            ..AudioOptions::default()
        };
        let outcome = converted(&six, 100, open_caps(LOSSLESS), options);
        assert_eq!(
            outcome.result.unwrap_err().kind(),
            "audio-target-channels",
            "{wanted}"
        );
    }
}

#[test]
fn a_narrower_sample_format_rounds_clips_and_is_reported() {
    let s24 = |value: i32| value.to_le_bytes()[..3].to_vec();
    let payload: Vec<u8> = [0x01_2345, 0x7F_FFFF, -384, -0x80_0000]
        .into_iter()
        .flat_map(s24)
        .collect();
    let outcome = converted_from(
        &spec(8_000, 1, SampleFormat::S24),
        &payload,
        TestDecoder::open,
        EncoderCaps {
            formats: &[SampleFormat::S16],
            ..open_caps(LOSSLESS)
        },
        AudioOptions::default(),
    );
    let report = outcome.result.as_ref().unwrap();

    assert_eq!(outcome.output().2, s16(&[291, 32_767, -2, -32_768]));
    assert_eq!(
        report.notes[0].text(),
        "Reduced 24-bit samples to 16-bit samples, rounded without dither."
    );
    assert_eq!(report.output.format, SampleFormat::S16);
}

#[test]
fn a_wider_sample_format_is_exact_and_needs_no_note() {
    let outcome = converted_from(
        &spec(8_000, 1, SampleFormat::S16),
        &s16(&[0x1234, -2]),
        TestDecoder::open,
        EncoderCaps {
            formats: &[SampleFormat::S24, SampleFormat::S32],
            ..open_caps(LOSSLESS)
        },
        AudioOptions::default(),
    );
    let report = outcome.result.as_ref().unwrap();

    assert!(report.notes.is_empty());
    assert_eq!(report.output.format, SampleFormat::S24);
    assert_eq!(outcome.output().2, [0x00, 0x34, 0x12, 0x00, 0xFE, 0xFF]);
}

fn from_float(
    format: SampleFormat,
    open: impl FnOnce(&Path) -> TestDecoder,
    options: AudioOptions,
) -> Outcome {
    let held: &'static [SampleFormat] = match format {
        SampleFormat::S16 => &[SampleFormat::S16],
        SampleFormat::S24 => &[SampleFormat::S24],
        SampleFormat::S32 => &[SampleFormat::S32],
        SampleFormat::F64 => &[SampleFormat::F64],
        _ => &[SampleFormat::F32],
    };
    converted_from(
        &spec(8_000, 1, SampleFormat::F32),
        &f32s(&[0.5, 2.0, -2.0]),
        open,
        EncoderCaps {
            formats: held,
            ..open_caps(LOSSLESS)
        },
        options,
    )
}

#[test]
fn a_float_source_is_clipped_into_an_integer_target() {
    for to in [SampleFormat::S16, SampleFormat::S24, SampleFormat::S32] {
        let outcome = from_float(to, TestDecoder::open, AudioOptions::default());
        assert_eq!(
            outcome.result.as_ref().unwrap().notes,
            [AudioNote::BitDepthReduced {
                from: SampleFormat::F32,
                to
            }]
        );
        if to == SampleFormat::S16 {
            assert_eq!(outcome.output().2, s16(&[16_384, 32_767, -32_768]));
        }

        let options = AudioOptions {
            fail_on_loss: true,
            ..AudioOptions::default()
        };
        from_float(to, TestDecoder::open, options).assert_refused_before_decoding(
            "audio-fidelity-loss",
            "Refusing to write 'OUTPUT': the conversion would lose fidelity (audio-bit-depth-reduced). Nothing was written to that path.",
        );
    }
}

#[test]
fn a_float_source_kept_as_float_or_decoded_from_a_lossy_codec_needs_no_note() {
    for to in [SampleFormat::F32, SampleFormat::F64] {
        let outcome = from_float(to, TestDecoder::open, AudioOptions::default());
        assert!(outcome.result.unwrap().notes.is_empty(), "{to}");
    }
    let lossy = |path: &Path| TestDecoder::open_as(path, LOSSY, AudioTags::default());
    let outcome = from_float(SampleFormat::S24, lossy, AudioOptions::default());
    assert!(outcome.result.unwrap().notes.is_empty());
}

#[test]
fn a_source_wider_than_any_held_format_takes_the_widest_and_says_so() {
    let outcome = converted(
        &spec(8_000, 1, SampleFormat::S32),
        10,
        EncoderCaps {
            formats: &[SampleFormat::S16, SampleFormat::S24],
            ..open_caps(LOSSLESS)
        },
        AudioOptions::default(),
    );
    let report = outcome.result.as_ref().unwrap();

    assert_eq!(report.output.format, SampleFormat::S24);
    assert_eq!(
        report.notes,
        [AudioNote::BitDepthReduced {
            from: SampleFormat::S32,
            to: SampleFormat::S24
        }]
    );
}

fn from_lossy(caps: EncoderCaps) -> Outcome {
    let mono = spec(8_000, 1, SampleFormat::S16);
    let open = |path: &Path| TestDecoder::open_as(path, LOSSY, AudioTags::default());
    converted_from(
        &mono,
        &ramp_payload(&mono, 100),
        open,
        caps,
        AudioOptions::default(),
    )
}

#[test]
fn lossy_to_lossy_reports_generation_loss() {
    let report = from_lossy(open_caps(LOSSY)).result.unwrap();

    assert_eq!(
        report.notes,
        [AudioNote::GenerationLoss {
            from: "TESTLOSSY",
            to: "TESTLOSSY"
        }]
    );
    assert_eq!(
        report.notes[0].text(),
        "TESTLOSSY and TESTLOSSY are both lossy, so this conversion loses quality a second time."
    );
    assert_eq!(report.notes[0].code(), "audio-generation-loss");
}

#[test]
fn lossless_to_lossy_reports_the_encode_loss() {
    let outcome = converted(
        &spec(8_000, 1, SampleFormat::S16),
        100,
        open_caps(LOSSY),
        AudioOptions::default(),
    );
    let report = outcome.result.as_ref().unwrap();

    assert_eq!(report.notes, [AudioNote::LossyEncode { to: "TESTLOSSY" }]);
    assert_eq!(
        report.notes[0].text(),
        "TESTLOSSY is lossy, so the output drops detail the lossless source holds."
    );
}

#[test]
fn lossy_to_lossless_and_lossless_to_lossless_carry_no_loss_note() {
    let report = from_lossy(open_caps(LOSSLESS)).result.unwrap();
    assert!(report.notes.is_empty());
}

fn full_tags() -> AudioTags {
    AudioTags {
        title: Some("Title".to_string()),
        artist: Some("Artist".to_string()),
        album: Some("Album".to_string()),
        album_artist: Some("Album Artist".to_string()),
        track: Some(NumberOf {
            number: 3,
            total: Some(12),
        }),
        disc: Some(NumberOf {
            number: 1,
            total: None,
        }),
        year: Some(1999),
        genre: Some("Genre".to_string()),
        comment: Some("Comment".to_string()),
        cover: Some(CoverArt {
            mime: "image/png".to_string(),
            data: vec![1, 2, 3],
        }),
    }
}

fn into_riff(tags: AudioTags) -> Outcome {
    let mono = spec(8_000, 1, SampleFormat::S16);
    let caps = EncoderCaps {
        tags: TagContainer::Riff,
        ..open_caps(LOSSLESS)
    };
    let open = |path: &Path| TestDecoder::open_with_tags(path, tags);
    converted_from(
        &mono,
        &ramp_payload(&mono, 100),
        open,
        caps,
        AudioOptions::default(),
    )
}

#[test]
fn tags_the_target_cannot_hold_are_counted_reported_and_never_edited() {
    let outcome = into_riff(full_tags());
    let report = outcome.result.unwrap();

    assert_eq!(report.tags.carried, 7);
    assert_eq!(
        report.tags.dropped,
        [TagField::AlbumArtist, TagField::Disc, TagField::Cover]
    );
    assert_eq!(
        report.notes[0].text(),
        "3 tag fields cannot be stored in RIFF INFO chunks and were left out: album artist, disc, cover art."
    );
    let seen = outcome.seen_tags.unwrap();
    let expected = AudioTags {
        album_artist: None,
        disc: None,
        cover: None,
        ..full_tags()
    };
    assert_eq!(seen, expected);
}

#[test]
fn a_single_dropped_tag_uses_the_singular() {
    let tags = AudioTags {
        title: Some("T".to_string()),
        disc: Some(NumberOf {
            number: 2,
            total: None,
        }),
        ..AudioTags::default()
    };

    assert_eq!(
        into_riff(tags).result.unwrap().notes[0].text(),
        "1 tag field cannot be stored in RIFF INFO chunks and was left out: disc."
    );
}

#[test]
fn fail_on_loss_refuses_a_lossy_conversion_before_decoding() {
    let options = AudioOptions {
        sample_rate: Some(22_050),
        fail_on_loss: true,
        ..AudioOptions::default()
    };
    let mono = spec(44_100, 1, SampleFormat::S16);
    let outcome = converted(&mono, 100, open_caps(LOSSY), options);
    outcome.assert_refused_before_decoding(
        "audio-fidelity-loss",
        "Refusing to write 'OUTPUT': the conversion would lose fidelity (audio-resampled, audio-lossy-encode). Nothing was written to that path.",
    );
}

#[test]
fn fail_on_loss_allows_a_conversion_that_loses_nothing() {
    let options = AudioOptions {
        channels: Some(2),
        fail_on_loss: true,
        ..AudioOptions::default()
    };
    let outcome = converted(
        &spec(8_000, 1, SampleFormat::S16),
        100,
        open_caps(LOSSLESS),
        options,
    );

    assert!(outcome.result.is_ok());
}
