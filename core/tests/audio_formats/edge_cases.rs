use iqleb_core::OutputFormat;

use super::support::{aiff_with, names, parse_wav, run, signal, wav, wav_with, Depth, RATE_44100};

#[test]
fn zero_length_data_is_refused_as_empty_and_leaves_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let wav_in = dir.path().join("a.wav");
    std::fs::write(&wav_in, wav(44_100, 2, Depth::S16, &[])).unwrap();
    let aiff_in = dir.path().join("a.aiff");
    std::fs::write(&aiff_in, aiff_with(RATE_44100, 2, 0, 16, None, &[], &[])).unwrap();
    for (input, to) in [(&wav_in, OutputFormat::Flac), (&aiff_in, OutputFormat::Wav)] {
        let output = dir.path().join(format!("out.{}", to.extension()));
        let error = run(input, &output, to).unwrap_err();
        assert_eq!(error.kind(), "empty-input");
        assert!(!output.exists());
    }
    assert_eq!(names(dir.path()), ["a.aiff", "a.wav"]);
}

#[test]
fn odd_data_sizes_are_padded_in_every_container() {
    let dir = tempfile::tempdir().unwrap();
    for (depth, channels, frames) in [
        (Depth::U8, 1_u16, 3_usize),
        (Depth::S24, 1, 5),
        (Depth::U8, 1, 1),
        (Depth::S24, 3, 3),
    ] {
        let data = signal(depth, usize::from(channels), frames);
        let input = dir.path().join("a.wav");
        std::fs::write(&input, wav(22_050, channels, depth, &data)).unwrap();
        let aiff = dir.path().join("a.aiff");
        let flac = dir.path().join("a.flac");
        let back = dir.path().join("b.wav");
        run(&input, &aiff, OutputFormat::Aiff).unwrap();
        run(&aiff, &flac, OutputFormat::Flac).unwrap();
        run(&flac, &back, OutputFormat::Wav).unwrap();
        let bytes = std::fs::read(&back).unwrap();
        assert_eq!(bytes.len() % 2, 0);
        assert_eq!(
            parse_wav(&bytes).data,
            data,
            "{depth:?} x{channels} {frames}"
        );
    }
}

#[test]
fn very_high_sample_rates_survive_wav_and_aiff_and_resample_into_flac_with_a_note() {
    let dir = tempfile::tempdir().unwrap();
    let data = signal(Depth::S24, 2, 3_000);
    let input = dir.path().join("a.wav");
    std::fs::write(&input, wav(705_600, 2, Depth::S24, &data)).unwrap();
    let aiff = dir.path().join("a.aiff");
    let back = dir.path().join("b.wav");
    run(&input, &aiff, OutputFormat::Aiff).unwrap();
    run(&aiff, &back, OutputFormat::Wav).unwrap();
    let parts = parse_wav(&std::fs::read(&back).unwrap());
    assert_eq!((parts.rate, parts.data), (705_600, data));

    let flac = dir.path().join("a.flac");
    let report = run(&input, &flac, OutputFormat::Flac).unwrap();
    assert_eq!(report.notes.len(), 1);
    assert_eq!(report.note_details[0].kind.code(), "audioResampled");
    assert!(report.notes[0].contains("655350"), "{}", report.notes[0]);
    assert_eq!(
        super::support::flac_streaminfo(&std::fs::read(&flac).unwrap()).0,
        655_350
    );
}

#[test]
fn truncated_wav_data_is_refused_and_the_existing_destination_survives() {
    let dir = tempfile::tempdir().unwrap();
    let mut file = wav(44_100, 2, Depth::S16, &signal(Depth::S16, 2, 2_000));
    file.truncate(file.len() - 100);
    let input = dir.path().join("a.wav");
    std::fs::write(&input, file).unwrap();
    let output = dir.path().join("a.flac");
    std::fs::write(&output, b"keep me").unwrap();
    let error = run(&input, &output, OutputFormat::Flac).unwrap_err();
    assert_eq!(error.kind(), "read-failed");
    assert!(error.to_string().contains("declares"), "{error}");
    assert_eq!(std::fs::read(&output).unwrap(), b"keep me");
    assert_eq!(names(dir.path()), ["a.flac", "a.wav"]);
}

#[test]
fn a_data_chunk_ending_inside_a_frame_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("a.wav");
    std::fs::write(&input, wav(44_100, 2, Depth::S16, &[0; 17])).unwrap();
    let error = run(&input, &dir.path().join("a.aiff"), OutputFormat::Aiff).unwrap_err();
    assert_eq!(error.kind(), "read-failed");
    assert!(error.to_string().contains("sample frame"), "{error}");
}

#[test]
fn more_channels_than_flac_holds_convert_to_wav_and_aiff_but_not_flac() {
    let dir = tempfile::tempdir().unwrap();
    let data = signal(Depth::S16, 10, 500);
    let input = dir.path().join("a.wav");
    std::fs::write(&input, wav(48_000, 10, Depth::S16, &data)).unwrap();
    let aiff = dir.path().join("a.aiff");
    let back = dir.path().join("b.wav");
    run(&input, &aiff, OutputFormat::Aiff).unwrap();
    run(&aiff, &back, OutputFormat::Wav).unwrap();
    assert_eq!(parse_wav(&std::fs::read(&back).unwrap()).data, data);
    let flac = dir.path().join("a.flac");
    let error = run(&input, &flac, OutputFormat::Flac).unwrap_err();
    assert_eq!(error.kind(), "audio-refused");
    assert!(error.to_string().contains("10 channels into"), "{error}");
    assert!(!flac.exists());
}

#[test]
fn a_wav_with_a_misaligned_data_chunk_and_a_trailing_junk_chunk_still_converts() {
    let dir = tempfile::tempdir().unwrap();
    let data = signal(Depth::S16, 1, 333);
    let input = dir.path().join("a.wav");
    std::fs::write(
        &input,
        wav_with(
            8_000,
            1,
            Depth::S16,
            &[vec![b'p', b'a', b'd', b' ', 1, 0, 0, 0, 7, 0]],
            &data,
        ),
    )
    .unwrap();
    let flac = dir.path().join("a.flac");
    let back = dir.path().join("b.wav");
    run(&input, &flac, OutputFormat::Flac).unwrap();
    run(&flac, &back, OutputFormat::Wav).unwrap();
    assert_eq!(parse_wav(&std::fs::read(&back).unwrap()).data, data);
}
