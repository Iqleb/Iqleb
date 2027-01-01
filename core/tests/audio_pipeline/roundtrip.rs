use iqleb_core::audio::{SampleFormat, CHUNK_SAMPLES};

use super::support::{
    convert_plain, names, read_test_file, spec, write_ramp, TestEncoder, ALL_FORMATS,
};

#[test]
fn every_sample_format_round_trips_bit_exact_across_many_chunks() {
    let dir = tempfile::tempdir().unwrap();
    for format in ALL_FORMATS {
        let source = spec(44_100, 2, *format);
        let input = dir.path().join("in.tc");
        let output = dir.path().join("out.tc");
        let payload = write_ramp(&input, &source, 100_000);
        let report = convert_plain(&input, &output, &mut TestEncoder::lossless()).unwrap();

        let (written, declared, bytes) = read_test_file(&output);
        assert_eq!(written, source, "{format}");
        assert_eq!(declared, 100_000);
        assert_eq!(bytes, payload, "{format}");
        assert_eq!(report.frames_in, 100_000);
        assert_eq!(report.frames_out, 100_000);
        assert!(report.notes.is_empty());
        assert_eq!(report.source, report.output);
        assert_eq!(names(dir.path()), ["in.tc", "out.tc"]);
    }
}

#[test]
fn defaults_preserve_rate_channel_count_and_bit_depth() {
    let dir = tempfile::tempdir().unwrap();
    let source = spec(96_000, 6, SampleFormat::S24);
    let input = dir.path().join("in.tc");
    let output = dir.path().join("out.tc");
    write_ramp(&input, &source, 5_000);
    let report = convert_plain(&input, &output, &mut TestEncoder::lossless()).unwrap();

    assert_eq!(report.output.sample_rate, 96_000);
    assert_eq!(report.output.layout.channels(), 6);
    assert_eq!(report.output.format, SampleFormat::S24);
    assert!(report.notes.is_empty());
}

#[test]
fn the_report_carries_sizes_and_the_encoder_sees_the_planned_spec() {
    let dir = tempfile::tempdir().unwrap();
    let source = spec(8_000, 1, SampleFormat::S16);
    let input = dir.path().join("in.tc");
    let output = dir.path().join("out.tc");
    write_ramp(&input, &source, 1_000);
    let mut encoder = TestEncoder::lossless();
    let report = convert_plain(&input, &output, &mut encoder).unwrap();

    assert_eq!(report.input_bytes, std::fs::metadata(&input).unwrap().len());
    assert_eq!(
        report.output_bytes,
        std::fs::metadata(&output).unwrap().len()
    );
    assert_eq!(encoder.seen_spec, Some(source));
    assert!(encoder.finished);
}

#[test]
fn the_decoder_is_never_asked_for_more_than_one_chunk() {
    let dir = tempfile::tempdir().unwrap();
    let source = spec(44_100, 2, SampleFormat::S16);
    let input = dir.path().join("in.tc");
    write_ramp(&input, &source, 90_000);
    let mut decoder = super::support::TestDecoder::open(&input);
    super::support::convert_with(
        &input,
        &dir.path().join("out.tc"),
        &mut decoder,
        &mut TestEncoder::lossless(),
        &Default::default(),
        &Default::default(),
    )
    .unwrap();

    assert_eq!(decoder.largest_request * 2, CHUNK_SAMPLES);
    assert_eq!(
        decoder.calls,
        90_000_usize.div_ceil(decoder.largest_request) + 1
    );
}
