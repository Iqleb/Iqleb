use iqleb_core::audio::{AudioLimits, AudioNote, AudioOptions, EncoderCaps, SampleFormat};

use super::support::{
    convert_with, open_caps, read_test_file, spec, write_test_file, TestDecoder, TestEncoder,
    LOSSLESS,
};

fn f64s(samples: &[f64]) -> Vec<u8> {
    samples
        .iter()
        .flat_map(|sample| sample.to_le_bytes())
        .collect()
}

fn convert(
    dir: &std::path::Path,
    source: &[f64],
    caps: EncoderCaps,
    options: AudioOptions,
) -> (iqleb_core::audio::AudioReport, Vec<u8>) {
    let input = dir.join("in.tc");
    write_test_file(
        &input,
        &spec(8_000, 1, SampleFormat::F64),
        source.len() as u64,
        &f64s(source),
    );
    let report = convert_with(
        &input,
        &dir.join("out.tc"),
        &mut TestDecoder::open(&input),
        &mut TestEncoder::new(caps),
        &options,
        &AudioLimits::default(),
    )
    .unwrap();
    (report, read_test_file(&dir.join("out.tc")).2)
}

#[test]
fn a_double_source_into_a_double_target_is_copied_bit_for_bit() {
    let dir = tempfile::tempdir().unwrap();
    let source = [0.1, -1.0e-300, 1.0 / 3.0, f64::MAX, f64::MIN_POSITIVE, -0.0];
    let (report, out) = convert(
        dir.path(),
        &source,
        open_caps(LOSSLESS),
        AudioOptions::default(),
    );
    assert_eq!(report.output.format, SampleFormat::F64);
    assert!(report.notes.is_empty());
    assert_eq!(out, f64s(&source));
}

#[test]
fn a_double_source_keeps_full_precision_through_a_channel_remix() {
    let dir = tempfile::tempdir().unwrap();
    let source = [1.0 / 3.0, 0.1];
    let (report, out) = convert(
        dir.path(),
        &source,
        open_caps(LOSSLESS),
        AudioOptions {
            channels: Some(2),
            ..AudioOptions::default()
        },
    );
    assert_eq!(report.output.format, SampleFormat::F64);
    assert_eq!(out, f64s(&[1.0 / 3.0, 1.0 / 3.0, 0.1, 0.1]));
}

#[test]
fn a_double_source_into_a_single_float_target_is_reported_as_reduced() {
    let dir = tempfile::tempdir().unwrap();
    let caps = EncoderCaps {
        formats: &[SampleFormat::F32],
        ..open_caps(LOSSLESS)
    };
    let (report, out) = convert(dir.path(), &[0.1], caps, AudioOptions::default());
    assert_eq!(report.output.format, SampleFormat::F32);
    assert_eq!(out, 0.1_f32.to_le_bytes());
    assert_eq!(
        report.notes,
        [AudioNote::BitDepthReduced {
            from: SampleFormat::F64,
            to: SampleFormat::F32
        }]
    );
}

#[test]
fn a_double_source_into_an_integer_target_takes_the_widest_and_says_so() {
    let dir = tempfile::tempdir().unwrap();
    let caps = EncoderCaps {
        formats: &[SampleFormat::S16, SampleFormat::S32],
        ..open_caps(LOSSLESS)
    };
    let (report, _) = convert(dir.path(), &[0.5], caps, AudioOptions::default());
    assert_eq!(report.output.format, SampleFormat::S32);
    assert_eq!(
        report.notes,
        [AudioNote::BitDepthReduced {
            from: SampleFormat::F64,
            to: SampleFormat::S32
        }]
    );
    assert_eq!(
        report.notes[0].text(),
        "Reduced 64-bit float samples to 32-bit samples, rounded without dither."
    );
}

#[test]
fn a_single_float_source_widens_into_a_double_only_target_without_a_note() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("in.tc");
    write_test_file(
        &input,
        &spec(8_000, 1, SampleFormat::F32),
        1,
        &0.5_f32.to_le_bytes(),
    );
    let caps = EncoderCaps {
        formats: &[SampleFormat::F64],
        ..open_caps(LOSSLESS)
    };
    let report = convert_with(
        &input,
        &dir.path().join("out.tc"),
        &mut TestDecoder::open(&input),
        &mut TestEncoder::new(caps),
        &AudioOptions::default(),
        &AudioLimits::default(),
    )
    .unwrap();
    assert_eq!(report.output.format, SampleFormat::F64);
    assert!(report.notes.is_empty());
    assert_eq!(read_test_file(&dir.path().join("out.tc")).2, f64s(&[0.5]));
}
