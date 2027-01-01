use std::path::Path;

use iqleb_core::audio::{
    AudioLimits, AudioOptions, AudioTags, CoverArt, SampleFormat, MAX_ART_BYTES, MAX_CHANNELS,
    MAX_DURATION_SECONDS, MAX_OUTPUT_BYTES, MAX_TAG_BYTES, MAX_TOTAL_SAMPLES,
};

use super::support::{
    convert_with, names, spec, write_ramp, write_test_file, TestDecoder, TestEncoder,
};

fn refuse(
    input: &Path,
    decoder: &mut TestDecoder,
    limits: &AudioLimits,
) -> iqleb_core::audio::AudioError {
    convert_with(
        input,
        &input.with_file_name("out.tc"),
        decoder,
        &mut TestEncoder::lossless(),
        &AudioOptions::default(),
        limits,
    )
    .unwrap_err()
}

fn assert_untouched(decoder: &TestDecoder, input: &Path) {
    assert_eq!(decoder.calls, 0, "refused before decoding");
    assert_eq!(names(input.parent().unwrap()), ["in.tc"]);
}

#[test]
fn the_documented_default_limits() {
    let limits = AudioLimits::default();
    assert_eq!(limits.max_duration_seconds, MAX_DURATION_SECONDS);
    assert_eq!(MAX_DURATION_SECONDS, 86_400);
    assert_eq!(MAX_TOTAL_SAMPLES, 8_589_934_592);
    assert_eq!(MAX_CHANNELS, 32);
    assert_eq!(MAX_TAG_BYTES, 1_048_576);
    assert_eq!(MAX_ART_BYTES, 16_777_216);
    assert_eq!(MAX_OUTPUT_BYTES, 34_359_738_368);
    assert_eq!(limits.memory_bytes, None);
}

#[test]
fn a_declared_duration_over_the_limit_is_refused_before_decoding() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("in.tc");
    write_test_file(
        &input,
        &spec(8_000, 1, SampleFormat::U8),
        8_000 * 90_000,
        &[],
    );
    let mut decoder = TestDecoder::open(&input);
    let error = refuse(&input, &mut decoder, &AudioLimits::default());

    assert_eq!(error.kind(), "audio-duration-limit");
    assert_eq!(
        error.to_string(),
        format!(
            "'{}' runs 25 h 0 min, longer than the 24 h 0 min Iqleb converts in one file. Convert a shorter recording instead.",
            input.display()
        )
    );
    assert_untouched(&decoder, &input);
}

#[test]
fn a_declared_sample_count_over_the_limit_is_refused_before_decoding() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("in.tc");
    write_test_file(&input, &spec(48_000, 2, SampleFormat::S16), 1_000, &[]);
    let limits = AudioLimits {
        max_total_samples: 1_999,
        ..AudioLimits::default()
    };
    let mut decoder = TestDecoder::open(&input);
    let error = refuse(&input, &mut decoder, &limits);

    assert_eq!(error.kind(), "audio-sample-limit");
    assert_eq!(
        error.to_string(),
        format!(
            "'{}' holds 2,000 samples (frames times channels), above the 1,999 limit. Convert a shorter or lower-rate recording instead.",
            input.display()
        )
    );
    assert_untouched(&decoder, &input);
}

#[test]
fn a_channel_count_over_the_limit_is_refused_before_decoding() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("in.tc");
    write_test_file(&input, &spec(48_000, 33, SampleFormat::S16), 10, &[]);
    let mut decoder = TestDecoder::open(&input);
    let error = refuse(&input, &mut decoder, &AudioLimits::default());

    assert_eq!(error.kind(), "audio-channel-limit");
    assert_eq!(
        error.to_string(),
        format!(
            "'{}' has 33 channels, above the 32 Iqleb converts.",
            input.display()
        )
    );
    assert_untouched(&decoder, &input);
}

#[test]
fn oversized_tag_text_is_refused_before_decoding() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("in.tc");
    write_ramp(&input, &spec(8_000, 1, SampleFormat::S16), 100);
    let tags = AudioTags {
        comment: Some("x".repeat(MAX_TAG_BYTES + 1)),
        ..AudioTags::default()
    };
    let mut decoder = TestDecoder::open_with_tags(&input, tags);
    let error = refuse(&input, &mut decoder, &AudioLimits::default());

    assert_eq!(error.kind(), "audio-tag-limit");
    assert_eq!(
        error.to_string(),
        format!(
            "'{}' carries 1.0 MiB of tag text, above the 1.0 MiB limit.",
            input.display()
        )
    );
    assert_untouched(&decoder, &input);
}

#[test]
fn oversized_cover_art_is_refused_before_decoding() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("in.tc");
    write_ramp(&input, &spec(8_000, 1, SampleFormat::S16), 100);
    let tags = AudioTags {
        cover: Some(CoverArt {
            mime: "image/png".to_string(),
            data: vec![0; 2048],
        }),
        ..AudioTags::default()
    };
    let limits = AudioLimits {
        max_art_bytes: 1024,
        ..AudioLimits::default()
    };
    let mut decoder = TestDecoder::open_with_tags(&input, tags);
    let error = refuse(&input, &mut decoder, &limits);

    assert_eq!(error.kind(), "audio-art-limit");
    assert_eq!(
        error.to_string(),
        format!(
            "'{}' embeds 2.0 KiB of cover art, above the 1.0 KiB limit.",
            input.display()
        )
    );
    assert_untouched(&decoder, &input);
}

#[test]
fn a_planned_output_over_the_byte_limit_is_refused_before_decoding() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("in.tc");
    write_test_file(&input, &spec(48_000, 2, SampleFormat::S16), 1_000_000, &[]);
    let limits = AudioLimits {
        max_output_bytes: 3_999_999,
        ..AudioLimits::default()
    };
    let mut decoder = TestDecoder::open(&input);
    let error = refuse(&input, &mut decoder, &limits);

    assert_eq!(error.kind(), "audio-output-limit");
    assert_eq!(
        error.to_string(),
        format!(
            "Converting '{}' would write about 3.8 MiB, above the 3.8 MiB one output may hold. Convert a shorter recording instead.",
            input.display()
        )
    );
    assert_untouched(&decoder, &input);
}

#[test]
fn a_planned_output_exactly_at_the_byte_limit_converts() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("in.tc");
    write_ramp(&input, &spec(8_000, 1, SampleFormat::S16), 1_000);
    let limits = AudioLimits {
        max_output_bytes: 2_000,
        ..AudioLimits::default()
    };
    let mut decoder = TestDecoder::open(&input);
    assert!(convert_with(
        &input,
        &dir.path().join("out.tc"),
        &mut decoder,
        &mut TestEncoder::lossless(),
        &AudioOptions::default(),
        &limits,
    )
    .is_ok());
}

#[test]
fn a_sample_rate_outside_the_supported_range_is_refused_before_decoding() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("in.tc");
    write_ramp(&input, &spec(8_000, 1, SampleFormat::S16), 100);
    let mut decoder = TestDecoder::open(&input);
    decoder.declare_rate(500);
    let error = refuse(&input, &mut decoder, &AudioLimits::default());

    assert_eq!(error.kind(), "audio-sample-rate");
    assert_eq!(
        error.to_string(),
        format!(
            "'{}' declares a sample rate of 500 Hz, outside the 1,000 to 768,000 Hz Iqleb converts.",
            input.display()
        )
    );
    assert_untouched(&decoder, &input);
}

#[test]
fn a_stream_that_outgrows_its_header_is_refused_while_decoding_and_publishes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("in.tc");
    write_ramp(&input, &spec(8_000, 1, SampleFormat::S16), 80_000);
    let limits = AudioLimits {
        max_duration_seconds: 5,
        ..AudioLimits::default()
    };

    let mut undeclared = TestDecoder::open(&input);
    undeclared.declare(None);
    let error = refuse(&input, &mut undeclared, &limits);
    assert_eq!(error.kind(), "audio-duration-limit");
    assert!(undeclared.calls > 0);

    let mut lying = TestDecoder::open(&input);
    lying.declare(Some(100));
    let error = refuse(&input, &mut lying, &limits);
    assert_eq!(error.kind(), "audio-duration-limit");
    assert!(
        error
            .to_string()
            .contains("longer than the 5 s Iqleb converts"),
        "{error}"
    );
    assert_eq!(names(dir.path()), ["in.tc"]);
}

#[test]
fn the_runtime_sample_limit_counts_frames_times_channels() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("in.tc");
    write_ramp(&input, &spec(8_000, 2, SampleFormat::S16), 50_000);
    let limits = AudioLimits {
        max_total_samples: 60_000,
        ..AudioLimits::default()
    };
    let mut decoder = TestDecoder::open(&input);
    decoder.declare(None);
    let error = refuse(&input, &mut decoder, &limits);

    assert_eq!(error.kind(), "audio-sample-limit");
    assert_eq!(names(dir.path()), ["in.tc"]);
}

#[test]
fn a_sample_count_exactly_at_the_limit_converts_and_one_more_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("in.tc");
    write_ramp(&input, &spec(8_000, 2, SampleFormat::S16), 500);
    let at_limit = AudioLimits {
        max_total_samples: 1_000,
        ..AudioLimits::default()
    };
    let mut decoder = TestDecoder::open(&input);
    assert!(convert_with(
        &input,
        &dir.path().join("out.tc"),
        &mut decoder,
        &mut TestEncoder::lossless(),
        &AudioOptions::default(),
        &at_limit,
    )
    .is_ok());

    let below = AudioLimits {
        max_total_samples: 999,
        ..AudioLimits::default()
    };
    let error = refuse(&input, &mut TestDecoder::open(&input), &below);
    assert_eq!(error.kind(), "audio-sample-limit");
}

fn converts_under(input: &Path, tags: AudioTags, limits: &AudioLimits) -> bool {
    convert_with(
        input,
        &input.with_file_name("out.tc"),
        &mut TestDecoder::open_with_tags(input, tags),
        &mut TestEncoder::lossless(),
        &AudioOptions::default(),
        limits,
    )
    .is_ok()
}

#[test]
fn a_channel_count_exactly_at_the_limit_converts_and_one_more_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("in.tc");
    write_ramp(&input, &spec(8_000, 2, SampleFormat::S16), 100);
    let limits = AudioLimits {
        max_channels: 2,
        ..AudioLimits::default()
    };
    assert!(converts_under(&input, AudioTags::default(), &limits));

    let below = AudioLimits {
        max_channels: 1,
        ..AudioLimits::default()
    };
    let error = refuse(&input, &mut TestDecoder::open(&input), &below);
    assert_eq!(error.kind(), "audio-channel-limit");
}

#[test]
fn a_duration_exactly_at_the_limit_converts_and_one_frame_more_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let limits = AudioLimits {
        max_duration_seconds: 1,
        ..AudioLimits::default()
    };
    let at_limit = dir.path().join("in.tc");
    write_ramp(&at_limit, &spec(8_000, 1, SampleFormat::S16), 8_000);
    assert!(converts_under(&at_limit, AudioTags::default(), &limits));

    let dir = tempfile::tempdir().unwrap();
    let over = dir.path().join("in.tc");
    write_ramp(&over, &spec(8_000, 1, SampleFormat::S16), 8_001);
    let error = refuse(&over, &mut TestDecoder::open(&over), &limits);
    assert_eq!(error.kind(), "audio-duration-limit");
}

#[test]
fn tag_text_exactly_at_the_limit_converts_and_one_byte_more_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("in.tc");
    write_ramp(&input, &spec(8_000, 1, SampleFormat::S16), 100);
    let limits = AudioLimits {
        max_tag_bytes: 10,
        ..AudioLimits::default()
    };
    let tags = |bytes: usize| AudioTags {
        comment: Some("x".repeat(bytes)),
        ..AudioTags::default()
    };
    assert!(converts_under(&input, tags(10), &limits));

    let error = refuse(
        &input,
        &mut TestDecoder::open_with_tags(&input, tags(11)),
        &limits,
    );
    assert_eq!(error.kind(), "audio-tag-limit");
}

#[test]
fn cover_art_exactly_at_the_limit_converts_and_one_byte_more_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("in.tc");
    write_ramp(&input, &spec(8_000, 1, SampleFormat::S16), 100);
    let limits = AudioLimits {
        max_art_bytes: 1_024,
        ..AudioLimits::default()
    };
    let tags = |bytes: usize| AudioTags {
        cover: Some(CoverArt {
            mime: "image/png".to_string(),
            data: vec![0; bytes],
        }),
        ..AudioTags::default()
    };
    assert!(converts_under(&input, tags(1_024), &limits));

    let error = refuse(
        &input,
        &mut TestDecoder::open_with_tags(&input, tags(1_025)),
        &limits,
    );
    assert_eq!(error.kind(), "audio-art-limit");
}

#[test]
fn a_declared_duration_is_reported_rounded_up_to_whole_seconds() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("in.tc");
    write_test_file(&input, &spec(8_000, 1, SampleFormat::U8), 8_001, &[]);
    let limits = AudioLimits {
        max_duration_seconds: 1,
        ..AudioLimits::default()
    };
    let error = refuse(&input, &mut TestDecoder::open(&input), &limits);

    assert_eq!(error.kind(), "audio-duration-limit");
    assert!(
        error.to_string().contains("runs 2 s, longer than the 1 s"),
        "{error}"
    );
}
