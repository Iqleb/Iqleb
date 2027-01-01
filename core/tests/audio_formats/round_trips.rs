use iqleb_core::OutputFormat;

use super::support::{flac_options, options, parse_wav, run, run_with, signal, wav, Depth};

#[test]
fn every_integer_depth_and_layout_survives_wav_aiff_flac_wav_bit_exact() {
    let dir = tempfile::tempdir().unwrap();
    for depth in Depth::INTEGER {
        for channels in [1_u16, 2, 6] {
            let data = signal(depth, usize::from(channels), 10_000);
            let input = dir.path().join("a.wav");
            std::fs::write(&input, wav(44_100, channels, depth, &data)).unwrap();
            let (aiff, flac, back) = (
                dir.path().join("b.aiff"),
                dir.path().join("c.flac"),
                dir.path().join("d.wav"),
            );
            run(&input, &aiff, OutputFormat::Aiff).unwrap();
            run(&aiff, &flac, OutputFormat::Flac).unwrap();
            let report = run(&flac, &back, OutputFormat::Wav).unwrap();
            assert!(
                report.notes.is_empty(),
                "{depth:?} {channels}: {:?}",
                report.notes
            );
            let parts = parse_wav(&std::fs::read(&back).unwrap());
            assert_eq!(parts.data, data, "{depth:?} {channels}");
            assert_eq!(parts.rate, 44_100);
            assert_eq!(parts.channels, channels);
            assert_eq!(usize::from(parts.bits), depth.bytes() * 8);
        }
    }
}

#[test]
fn float_samples_round_trip_bit_exact_between_wav_and_aiff() {
    let dir = tempfile::tempdir().unwrap();
    for channels in [1_u16, 2, 6] {
        let data = signal(Depth::F32, usize::from(channels), 5_000);
        let input = dir.path().join("a.wav");
        std::fs::write(&input, wav(48_000, channels, Depth::F32, &data)).unwrap();
        let (aiff, back) = (dir.path().join("b.aifc"), dir.path().join("c.wav"));
        run(&input, &aiff, OutputFormat::Aiff).unwrap();
        run(&aiff, &back, OutputFormat::Wav).unwrap();
        let parts = parse_wav(&std::fs::read(&back).unwrap());
        assert_eq!(parts.tag, if channels > 2 { 0xFFFE } else { 3 });
        assert_eq!(parts.data, data, "{channels}");
    }
}

#[test]
fn every_flac_level_decodes_back_to_the_same_samples() {
    let dir = tempfile::tempdir().unwrap();
    for depth in [Depth::S16, Depth::S24] {
        let data = signal(depth, 2, 9_000);
        let input = dir.path().join("a.wav");
        std::fs::write(&input, wav(44_100, 2, depth, &data)).unwrap();
        let first = dir.path().join("b.flac");
        run(&input, &first, OutputFormat::Flac).unwrap();
        let mut smallest = u64::MAX;
        for level in 0..=8 {
            let flac = dir.path().join("c.flac");
            let back = dir.path().join("d.wav");
            let report = run_with(&first, &flac, &flac_options(level)).unwrap();
            smallest = smallest.min(report.output_bytes);
            run(&flac, &back, OutputFormat::Wav)
                .unwrap_or_else(|error| panic!("{depth:?} level {level}: {error}"));
            assert_eq!(
                parse_wav(&std::fs::read(&back).unwrap()).data,
                data,
                "level {level}"
            );
        }
        assert!(smallest < data.len() as u64, "{depth:?}");
    }
}

#[test]
fn full_scale_extremes_and_silence_survive_flac() {
    let dir = tempfile::tempdir().unwrap();
    for depth in Depth::INTEGER {
        let width = depth.bytes();
        let mut data = Vec::new();
        for frame in 0..9_000_usize {
            let sample: Vec<u8> = match (frame / 1_500) % 4 {
                0 => vec![0; width],
                1 => {
                    let mut bytes = vec![0xFF; width];
                    bytes[width - 1] = 0x7F;
                    if depth == Depth::U8 {
                        bytes = vec![0xFF];
                    }
                    bytes
                }
                2 => {
                    let mut bytes = vec![0; width];
                    bytes[width - 1] = 0x80;
                    if depth == Depth::U8 {
                        bytes = vec![0];
                    }
                    bytes
                }
                _ => vec![if frame % 2 == 0 { 0xAA } else { 0x55 }; width],
            };
            data.extend(&sample);
            data.extend(&sample);
        }
        let input = dir.path().join("a.wav");
        std::fs::write(&input, wav(44_100, 2, depth, &data)).unwrap();
        let (flac, back) = (dir.path().join("b.flac"), dir.path().join("c.wav"));
        run(&input, &flac, OutputFormat::Flac).unwrap();
        run(&flac, &back, OutputFormat::Wav).unwrap();
        assert_eq!(
            parse_wav(&std::fs::read(&back).unwrap()).data,
            data,
            "{depth:?}"
        );
    }
}

#[test]
fn block_boundary_lengths_round_trip_through_flac() {
    let dir = tempfile::tempdir().unwrap();
    for frames in [
        1_usize, 2, 15, 16, 17, 1151, 1152, 4095, 4096, 4097, 8192, 8193,
    ] {
        let data = signal(Depth::S16, 2, frames);
        let input = dir.path().join("a.wav");
        std::fs::write(&input, wav(44_100, 2, Depth::S16, &data)).unwrap();
        let (flac, back) = (dir.path().join("b.flac"), dir.path().join("c.wav"));
        run(&input, &flac, OutputFormat::Flac).unwrap();
        run(&flac, &back, OutputFormat::Wav).unwrap();
        assert_eq!(
            parse_wav(&std::fs::read(&back).unwrap()).data,
            data,
            "{frames} frames"
        );
    }
}

#[test]
fn same_format_output_needs_an_explicit_flac_level() {
    let dir = tempfile::tempdir().unwrap();
    let data = signal(Depth::S16, 2, 3_000);
    let wav_path = dir.path().join("a.wav");
    std::fs::write(&wav_path, wav(44_100, 2, Depth::S16, &data)).unwrap();
    let flac = dir.path().join("a.flac");
    run(&wav_path, &flac, OutputFormat::Flac).unwrap();

    let refused = run(&wav_path, &dir.path().join("b.wav"), OutputFormat::Wav).unwrap_err();
    assert_eq!(refused.kind(), "unsupported-conversion");
    let refused = run(&flac, &dir.path().join("b.flac"), OutputFormat::Flac).unwrap_err();
    assert_eq!(refused.kind(), "unsupported-conversion");
    run_with(&flac, &dir.path().join("b.flac"), &flac_options(8)).unwrap();
    assert!(!dir.path().join("b.wav").exists());
}

#[test]
fn same_format_output_converts_with_a_sample_rate_or_channel_count() {
    let dir = tempfile::tempdir().unwrap();
    let data = signal(Depth::S16, 2, 3_000);
    let wav_path = dir.path().join("a.wav");
    std::fs::write(&wav_path, wav(44_100, 2, Depth::S16, &data)).unwrap();
    let mut mono = options(OutputFormat::Wav);
    mono.audio.channels = Some(1);
    let report = run_with(&wav_path, &dir.path().join("mono.wav"), &mono).unwrap();
    assert!(
        report.notes.iter().any(|note| note.contains("mono")),
        "{:?}",
        report.notes
    );

    let flac = dir.path().join("a.flac");
    run(&wav_path, &flac, OutputFormat::Flac).unwrap();
    let mut rate = options(OutputFormat::Flac);
    rate.audio.sample_rate = Some(22_050);
    let report = run_with(&flac, &dir.path().join("b.flac"), &rate).unwrap();
    assert!(
        report.notes.iter().any(|note| note.contains("22050 Hz")),
        "{:?}",
        report.notes
    );
}

#[test]
fn aiff_and_flac_reach_m4a_caf_and_au_and_come_back_bit_exact() {
    let dir = tempfile::tempdir().unwrap();
    let data = signal(Depth::S16, 2, 10_000);
    let input = dir.path().join("a.wav");
    std::fs::write(&input, wav(44_100, 2, Depth::S16, &data)).unwrap();
    let (aiff, flac) = (dir.path().join("b.aiff"), dir.path().join("c.flac"));
    run(&input, &aiff, OutputFormat::Aiff).unwrap();
    run(&input, &flac, OutputFormat::Flac).unwrap();
    for (source, to) in [
        (&aiff, OutputFormat::M4a),
        (&aiff, OutputFormat::Caf),
        (&aiff, OutputFormat::Au),
        (&flac, OutputFormat::Au),
    ] {
        let made = dir.path().join(format!("made.{}", to.extension()));
        let back = dir.path().join("back.wav");
        run(source, &made, to).unwrap_or_else(|error| panic!("{source:?} -> {to:?}: {error}"));
        run(&made, &back, OutputFormat::Wav).unwrap();
        let parts = parse_wav(&std::fs::read(&back).unwrap());
        assert_eq!(parts.data, data, "{source:?} -> {to:?}");
        assert_eq!(
            (parts.rate, parts.channels, parts.bits),
            (44_100, 2, 16),
            "{source:?} -> {to:?}"
        );
    }
}
