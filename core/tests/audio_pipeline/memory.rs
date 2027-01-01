use iqleb_core::audio::{AudioLimits, AudioOptions, SampleFormat, SampleRates, CHUNK_SAMPLES};

use super::support::{
    convert_plain, convert_with, names, open_caps, spec, write_ramp, TestDecoder, TestEncoder,
    LOSSLESS,
};

#[test]
fn codec_working_sets_are_charged_to_the_peak() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("in.tc");
    write_ramp(&input, &spec(44_100, 2, SampleFormat::S16), 50_000);
    let base = convert_plain(
        &input,
        &dir.path().join("a.tc"),
        &mut TestEncoder::lossless(),
    )
    .unwrap()
    .peak_memory_bytes;

    let mut decoder = TestDecoder::open(&input);
    decoder.working_set = 3_000_000;
    let mut encoder = TestEncoder::lossless();
    encoder.working_set = 5_000_000;
    let charged = convert_with(
        &input,
        &dir.path().join("b.tc"),
        &mut decoder,
        &mut encoder,
        &AudioOptions::default(),
        &AudioLimits::default(),
    )
    .unwrap()
    .peak_memory_bytes;

    assert_eq!(charged - base, (3_000_000 - 4_096) + (5_000_000 - 8_192));
}

#[test]
fn memory_stays_one_chunk_however_long_the_file_is() {
    let dir = tempfile::tempdir().unwrap();
    let source = spec(44_100, 2, SampleFormat::S24);
    let short = dir.path().join("short.tc");
    let long = dir.path().join("long.tc");
    write_ramp(&short, &source, 20_000);
    write_ramp(&long, &source, 600_000);
    let short_peak = convert_plain(
        &short,
        &dir.path().join("s.tc"),
        &mut TestEncoder::lossless(),
    )
    .unwrap()
    .peak_memory_bytes;
    let long_peak = convert_plain(
        &long,
        &dir.path().join("l.tc"),
        &mut TestEncoder::lossless(),
    )
    .unwrap()
    .peak_memory_bytes;

    assert_eq!(short_peak, long_peak);
    assert!(long_peak < 2 * CHUNK_SAMPLES * source.format.bytes() + 100_000);
}

#[test]
fn a_run_over_budget_is_refused_before_any_decoding() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("in.tc");
    write_ramp(&input, &spec(44_100, 2, SampleFormat::S16), 10_000);
    let limits = AudioLimits {
        memory_bytes: Some(1_000),
        ..AudioLimits::default()
    };
    let mut decoder = TestDecoder::open(&input);
    let error = convert_with(
        &input,
        &dir.path().join("out.tc"),
        &mut decoder,
        &mut TestEncoder::lossless(),
        &AudioOptions::default(),
        &limits,
    )
    .unwrap_err();

    assert_eq!(error.kind(), "audio-needs-memory");
    assert!(
        error.to_string().contains("IQLEB_MEMORY_BUDGET_MB"),
        "{error}"
    );
    assert_eq!(decoder.calls, 0);
    assert_eq!(names(dir.path()), ["in.tc"]);
}

#[test]
fn a_decoder_working_set_that_grows_past_the_budget_stops_the_conversion() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("in.tc");
    write_ramp(&input, &spec(44_100, 2, SampleFormat::S16), 400_000);
    let limits = AudioLimits {
        memory_bytes: Some(10_000_000),
        ..AudioLimits::default()
    };
    let mut decoder = TestDecoder::open(&input);
    decoder.grow_after_calls = Some((2, 100_000_000));
    let error = convert_with(
        &input,
        &dir.path().join("out.tc"),
        &mut decoder,
        &mut TestEncoder::lossless(),
        &AudioOptions::default(),
        &limits,
    )
    .unwrap_err();

    assert_eq!(error.kind(), "audio-needs-memory");
    assert_eq!(decoder.calls, 3);
    assert_eq!(names(dir.path()), ["in.tc"]);
}

#[test]
fn a_large_upsampling_ratio_shrinks_the_chunk_so_the_output_stays_bounded() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("in.tc");
    write_ramp(&input, &spec(8_000, 1, SampleFormat::S16), 4_000);
    let mut decoder = TestDecoder::open(&input);
    let options = AudioOptions {
        sample_rate: Some(192_000),
        ..AudioOptions::default()
    };
    let mut caps = open_caps(LOSSLESS);
    caps.sample_rates = SampleRates::ANY;
    convert_with(
        &input,
        &dir.path().join("out.tc"),
        &mut decoder,
        &mut TestEncoder::new(caps),
        &options,
        &AudioLimits::default(),
    )
    .unwrap();

    assert_eq!(decoder.largest_request, CHUNK_SAMPLES / 24);
}

#[test]
fn a_budget_exactly_at_the_peak_converts_and_one_byte_less_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("in.tc");
    write_ramp(&input, &spec(44_100, 2, SampleFormat::S16), 50_000);
    let peak = convert_plain(
        &input,
        &dir.path().join("a.tc"),
        &mut TestEncoder::lossless(),
    )
    .unwrap()
    .peak_memory_bytes;
    let run = |budget: usize| {
        convert_with(
            &input,
            &dir.path().join("b.tc"),
            &mut TestDecoder::open(&input),
            &mut TestEncoder::lossless(),
            &AudioOptions::default(),
            &AudioLimits {
                memory_bytes: Some(budget),
                ..AudioLimits::default()
            },
        )
    };

    assert!(run(peak).is_ok());
    assert_eq!(run(peak - 1).unwrap_err().kind(), "audio-needs-memory");
}

#[test]
fn a_resampled_run_charges_its_chunk_buffers_and_one_spare_output_frame() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("in.tc");
    write_ramp(&input, &spec(44_100, 1, SampleFormat::S16), 70_000);
    let options = AudioOptions {
        sample_rate: Some(48_000),
        ..AudioOptions::default()
    };
    let report = convert_with(
        &input,
        &dir.path().join("out.tc"),
        &mut TestDecoder::open(&input),
        &mut TestEncoder::new(open_caps(LOSSLESS)),
        &options,
        &AudioLimits::default(),
    )
    .unwrap();

    assert_eq!(report.peak_memory_bytes, 1_882_784);
}
