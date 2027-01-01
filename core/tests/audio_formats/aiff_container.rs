use iqleb_core::OutputFormat;

use super::support::{
    aiff_with, parse_wav, position_of, run, signal, swapped, wav, Depth, RATE_44100, RATE_48000,
};

#[test]
fn extended_sample_rates_are_read_and_written_exactly() {
    let dir = tempfile::tempdir().unwrap();
    for rate in [
        8_000, 11_025, 22_050, 44_100, 48_000, 88_200, 96_000, 192_000, 705_600, 768_000,
    ] {
        let data = signal(Depth::S16, 2, 200);
        let input = dir.path().join("a.wav");
        std::fs::write(&input, wav(rate, 2, Depth::S16, &data)).unwrap();
        let (aiff, back) = (dir.path().join("b.aiff"), dir.path().join("c.wav"));
        run(&input, &aiff, OutputFormat::Aiff).unwrap();
        run(&aiff, &back, OutputFormat::Wav).unwrap();
        assert_eq!(parse_wav(&std::fs::read(&back).unwrap()).rate, rate);
    }
}

#[test]
fn the_written_comm_chunk_carries_the_standard_80_bit_rate() {
    let dir = tempfile::tempdir().unwrap();
    for (rate, extended) in [(44_100, RATE_44100), (48_000, RATE_48000)] {
        let input = dir.path().join("a.wav");
        std::fs::write(
            &input,
            wav(rate, 1, Depth::S16, &signal(Depth::S16, 1, 100)),
        )
        .unwrap();
        let aiff = dir.path().join("a.aiff");
        run(&input, &aiff, OutputFormat::Aiff).unwrap();
        let bytes = std::fs::read(&aiff).unwrap();
        let at = position_of(&bytes, b"COMM");
        assert_eq!(&bytes[at + 8 + 8..at + 8 + 18], &extended);
        assert_eq!(&bytes[..4], b"FORM");
        assert_eq!(
            u32::from_be_bytes(bytes[4..8].try_into().unwrap()) as usize,
            bytes.len() - 8
        );
        assert_eq!(&bytes[8..12], b"AIFF");
    }
}

#[test]
fn big_endian_pcm_reads_for_every_depth() {
    let dir = tempfile::tempdir().unwrap();
    for (depth, bits) in [(Depth::S16, 16), (Depth::S24, 24), (Depth::S32, 32)] {
        let little = signal(depth, 2, 321);
        let big = swapped(&little, depth.bytes());
        let input = dir.path().join("a.aiff");
        std::fs::write(&input, aiff_with(RATE_44100, 2, 321, bits, None, &[], &big)).unwrap();
        let back = dir.path().join("b.wav");
        run(&input, &back, OutputFormat::Wav).unwrap();
        assert_eq!(
            parse_wav(&std::fs::read(&back).unwrap()).data,
            little,
            "{bits}"
        );
    }
}

#[test]
fn eight_bit_aiff_is_signed_and_becomes_offset_binary() {
    let dir = tempfile::tempdir().unwrap();
    let signed: Vec<u8> = (0..=255_u8).collect();
    let input = dir.path().join("a.aiff");
    std::fs::write(&input, aiff_with(RATE_44100, 1, 256, 8, None, &[], &signed)).unwrap();
    let back = dir.path().join("b.wav");
    run(&input, &back, OutputFormat::Wav).unwrap();
    let unsigned: Vec<u8> = signed.iter().map(|byte| byte ^ 0x80).collect();
    assert_eq!(parse_wav(&std::fs::read(&back).unwrap()).data, unsigned);
    let again = dir.path().join("c.aiff");
    run(&back, &again, OutputFormat::Aiff).unwrap();
    let bytes = std::fs::read(&again).unwrap();
    assert!(bytes.windows(256).any(|window| window == signed.as_slice()));
}

#[test]
fn uncompressed_aifc_variants_read() {
    let dir = tempfile::tempdir().unwrap();
    let little = signal(Depth::S16, 2, 400);
    let big = swapped(&little, 2);
    let float = signal(Depth::F32, 2, 400);
    let float_big = swapped(&float, 4);
    let unsigned = signal(Depth::U8, 2, 400);
    type Case<'a> = (&'a [u8; 4], u16, &'a Vec<u8>, &'a Vec<u8>, Depth);
    let cases: [Case; 5] = [
        (b"NONE", 16, &big, &little, Depth::S16),
        (b"twos", 16, &big, &little, Depth::S16),
        (b"sowt", 16, &little, &little, Depth::S16),
        (b"fl32", 32, &float_big, &float, Depth::F32),
        (b"raw ", 8, &unsigned, &unsigned, Depth::U8),
    ];
    for (kind, bits, stored, expected, depth) in cases {
        let input = dir.path().join("a.aifc");
        std::fs::write(
            &input,
            aiff_with(RATE_44100, 2, 400, bits, Some(kind), &[], stored),
        )
        .unwrap();
        let back = dir.path().join("b.wav");
        run(&input, &back, OutputFormat::Wav).unwrap();
        let parts = parse_wav(&std::fs::read(&back).unwrap());
        assert_eq!(&parts.data, expected, "{}", String::from_utf8_lossy(kind));
        assert_eq!(usize::from(parts.bits), depth.bytes() * 8);
    }
}

#[test]
fn float_wav_becomes_aifc_with_a_version_chunk() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("a.wav");
    std::fs::write(
        &input,
        wav(44_100, 2, Depth::F32, &signal(Depth::F32, 2, 50)),
    )
    .unwrap();
    let aiff = dir.path().join("a.aiff");
    run(&input, &aiff, OutputFormat::Aiff).unwrap();
    let bytes = std::fs::read(&aiff).unwrap();
    assert_eq!(&bytes[8..12], b"AIFC");
    assert!(bytes.windows(4).any(|window| window == b"FVER"));
    assert!(bytes.windows(4).any(|window| window == b"fl32"));
}

#[test]
fn compressed_aifc_and_misdeclared_double_precision_are_refused() {
    let dir = tempfile::tempdir().unwrap();
    for (kind, bits, wanted) in [
        (b"ima4", 16, "ima4"),
        (b"fl64", 32, "32-bit samples"),
        (b"ulaw", 16, "ulaw"),
    ] {
        let input = dir.path().join("a.aifc");
        std::fs::write(
            &input,
            aiff_with(RATE_44100, 1, 4, bits, Some(kind), &[], &[0; 16]),
        )
        .unwrap();
        let output = dir.path().join("a.wav");
        let error = run(&input, &output, OutputFormat::Wav).unwrap_err();
        assert_eq!(error.kind(), "read-failed");
        assert!(error.to_string().contains(wanted), "{error}");
        assert!(!output.exists());
    }
}

#[test]
fn odd_sound_data_is_padded_and_the_form_size_stays_even() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("a.wav");
    std::fs::write(&input, wav(8_000, 1, Depth::S24, &signal(Depth::S24, 1, 3))).unwrap();
    let aiff = dir.path().join("a.aiff");
    run(&input, &aiff, OutputFormat::Aiff).unwrap();
    let bytes = std::fs::read(&aiff).unwrap();
    assert_eq!(bytes.len() % 2, 0);
    let at = position_of(&bytes, b"SSND");
    assert_eq!(
        u32::from_be_bytes(bytes[at + 4..at + 8].try_into().unwrap()),
        8 + 9
    );
    let back = dir.path().join("b.wav");
    run(&aiff, &back, OutputFormat::Wav).unwrap();
    assert_eq!(
        parse_wav(&std::fs::read(&back).unwrap()).data,
        signal(Depth::S24, 1, 3)
    );
}

#[test]
fn a_truncated_sound_chunk_is_refused_and_leaves_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let mut file = aiff_with(RATE_44100, 2, 1_000, 16, None, &[], &vec![0; 4_000]);
    file.truncate(file.len() - 1_500);
    let input = dir.path().join("a.aiff");
    std::fs::write(&input, file).unwrap();
    let output = dir.path().join("a.wav");
    let error = run(&input, &output, OutputFormat::Wav).unwrap_err();
    assert_eq!(error.kind(), "read-failed");
    assert!(!output.exists());
    assert_eq!(super::support::names(dir.path()), ["a.aiff"]);
}

#[test]
fn an_aifc_file_can_be_rewritten_as_plain_aiff_but_an_aiff_cannot_be_copied_onto_itself() {
    let dir = tempfile::tempdir().unwrap();
    let little = signal(Depth::S16, 2, 300);
    let input = dir.path().join("a.aifc");
    std::fs::write(
        &input,
        aiff_with(RATE_44100, 2, 300, 16, Some(b"sowt"), &[], &little),
    )
    .unwrap();
    let plain = dir.path().join("a.aiff");
    run(&input, &plain, OutputFormat::Aiff).unwrap();
    let bytes = std::fs::read(&plain).unwrap();
    assert_eq!(&bytes[8..12], b"AIFF");
    let at = position_of(&bytes, b"SSND");
    assert_eq!(
        &bytes[at + 16..at + 16 + little.len()],
        swapped(&little, 2).as_slice()
    );
    let refused = run(&plain, &dir.path().join("b.aiff"), OutputFormat::Aiff).unwrap_err();
    assert_eq!(refused.kind(), "unsupported-conversion");
}
