use iqleb_core::audio::AudioOptions;
use iqleb_core::{ConvertOptions, OutputFormat};

use super::support::{
    aiff_with, fmt_body, names, parse_wav, position_of, run, run_with, signal, swapped, wav,
    wav_from_fmt, Depth, RATE_44100,
};

fn extensible_double(channels: u16) -> Vec<u8> {
    let mut body = Vec::new();
    body.extend(0xFFFE_u16.to_le_bytes());
    body.extend(channels.to_le_bytes());
    body.extend(48_000_u32.to_le_bytes());
    body.extend((48_000 * u32::from(channels) * 8).to_le_bytes());
    body.extend((channels * 8).to_le_bytes());
    body.extend(64_u16.to_le_bytes());
    body.extend(22_u16.to_le_bytes());
    body.extend(64_u16.to_le_bytes());
    body.extend(0x3_u32.to_le_bytes());
    body.extend(3_u16.to_le_bytes());
    body.extend([0, 0, 0, 0, 0x10, 0, 0x80, 0, 0, 0xAA, 0, 0x38, 0x9B, 0x71]);
    body
}

#[test]
fn double_samples_round_trip_bit_exact_through_aifc() {
    let dir = tempfile::tempdir().unwrap();
    for channels in [1_u16, 2, 6] {
        let data = signal(Depth::F64, usize::from(channels), 5_000);
        let input = dir.path().join("a.wav");
        std::fs::write(&input, wav(48_000, channels, Depth::F64, &data)).unwrap();
        let (aiff, back) = (dir.path().join("b.aifc"), dir.path().join("c.wav"));
        let first = run(&input, &aiff, OutputFormat::Aiff).unwrap();
        let second = run(&aiff, &back, OutputFormat::Wav).unwrap();
        assert!(first.notes.is_empty(), "{:?}", first.notes);
        assert!(second.notes.is_empty(), "{:?}", second.notes);
        let parts = parse_wav(&std::fs::read(&back).unwrap());
        assert_eq!(parts.tag, if channels > 2 { 0xFFFE } else { 3 });
        assert_eq!(parts.bits, 64);
        assert_eq!(parts.data, data, "{channels}");
    }
}

#[test]
fn the_double_fixture_is_not_representable_in_single_precision() {
    let data = signal(Depth::F64, 1, 100);
    let through_f32: Vec<u8> = data
        .as_chunks::<8>()
        .0
        .iter()
        .flat_map(|b| f64::from(f64::from_le_bytes(*b) as f32).to_le_bytes())
        .collect();
    assert_ne!(through_f32, data);
}

#[test]
fn the_written_aifc_names_the_double_precision_compression() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("a.wav");
    std::fs::write(
        &input,
        wav(44_100, 2, Depth::F64, &signal(Depth::F64, 2, 50)),
    )
    .unwrap();
    let aiff = dir.path().join("a.aiff");
    run(&input, &aiff, OutputFormat::Aiff).unwrap();
    let bytes = std::fs::read(&aiff).unwrap();
    assert_eq!(&bytes[8..12], b"AIFC");
    assert!(bytes.windows(4).any(|window| window == b"FVER"));
    assert!(bytes.windows(4).any(|window| window == b"fl64"));
    assert!(!bytes.windows(4).any(|window| window == b"fl32"));
    let at = position_of(&bytes, b"COMM");
    assert_eq!(
        u16::from_be_bytes([bytes[at + 8 + 6], bytes[at + 8 + 7]]),
        64
    );
}

#[test]
fn big_endian_fl64_reads_in_either_case() {
    let dir = tempfile::tempdir().unwrap();
    let little = signal(Depth::F64, 2, 400);
    let big = swapped(&little, 8);
    for kind in [b"fl64", b"FL64"] {
        let input = dir.path().join("a.aifc");
        std::fs::write(
            &input,
            aiff_with(RATE_44100, 2, 400, 64, Some(kind), &[], &big),
        )
        .unwrap();
        let back = dir.path().join("b.wav");
        run(&input, &back, OutputFormat::Wav).unwrap();
        let parts = parse_wav(&std::fs::read(&back).unwrap());
        assert_eq!(parts.data, little);
        assert_eq!(parts.bits, 64);
    }
}

#[test]
fn extensible_double_is_read_and_written() {
    let dir = tempfile::tempdir().unwrap();
    let data = signal(Depth::F64, 2, 500);
    let input = dir.path().join("a.wav");
    std::fs::write(&input, wav_from_fmt(&extensible_double(2), &[], &data)).unwrap();
    let (aiff, back) = (dir.path().join("a.aifc"), dir.path().join("b.wav"));
    run(&input, &aiff, OutputFormat::Aiff).unwrap();
    run(&aiff, &back, OutputFormat::Wav).unwrap();
    assert_eq!(parse_wav(&std::fs::read(&back).unwrap()).data, data);
}

#[test]
fn a_double_wav_with_a_misaligned_data_chunk_is_damaged() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("a.wav");
    std::fs::write(
        &input,
        wav_from_fmt(&fmt_body(8_000, 1, Depth::F64), &[], &[0; 12]),
    )
    .unwrap();
    let error = run(&input, &dir.path().join("a.aiff"), OutputFormat::Aiff).unwrap_err();
    assert_eq!(error.kind(), "read-failed");
}

#[test]
fn double_samples_to_flac_report_the_depth_change() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("a.wav");
    std::fs::write(
        &input,
        wav(44_100, 1, Depth::F64, &signal(Depth::F64, 1, 2_000)),
    )
    .unwrap();
    let flac = dir.path().join("a.flac");
    let report = run(&input, &flac, OutputFormat::Flac).unwrap();
    let notes: Vec<_> = report.notes.iter().map(|note| note.as_str()).collect();
    assert!(
        notes
            .iter()
            .any(|text| text.contains("Reduced 64-bit float samples to 32-bit samples")),
        "{notes:?}"
    );
}

#[test]
fn fail_on_loss_refuses_double_samples_into_flac_and_publishes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("a.wav");
    std::fs::write(
        &input,
        wav(44_100, 1, Depth::F64, &signal(Depth::F64, 1, 2_000)),
    )
    .unwrap();
    let flac = dir.path().join("a.flac");
    let options = ConvertOptions {
        to: OutputFormat::Flac,
        fail_on_loss: true,
        audio: AudioOptions::default(),
        ..ConvertOptions::default()
    };
    let error = run_with(&input, &flac, &options).unwrap_err();
    assert_eq!(error.kind(), "fidelity-loss");
    assert!(
        error.to_string().contains("(audioBitDepthReduced)"),
        "{error}"
    );
    assert!(!flac.exists());
    assert_eq!(names(dir.path()), ["a.wav"]);
}

#[test]
fn double_samples_resample_without_narrowing_the_format() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("a.wav");
    std::fs::write(
        &input,
        wav(48_000, 1, Depth::F64, &signal(Depth::F64, 1, 4_800)),
    )
    .unwrap();
    let output = dir.path().join("a.aiff");
    let options = ConvertOptions {
        to: OutputFormat::Aiff,
        audio: AudioOptions {
            sample_rate: Some(24_000),
            ..AudioOptions::default()
        },
        ..ConvertOptions::default()
    };
    let report = run_with(&input, &output, &options).unwrap();
    assert!(report.notes.iter().all(|note| !note.contains("Reduced")));
    let back = dir.path().join("b.wav");
    run(&output, &back, OutputFormat::Wav).unwrap();
    let parts = parse_wav(&std::fs::read(&back).unwrap());
    assert_eq!(parts.bits, 64);
    assert_eq!(parts.data.len(), 2_400 * 8);
}
