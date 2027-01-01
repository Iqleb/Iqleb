use iqleb_core::audio::AuEncoding;
use iqleb_core::OutputFormat;

use super::support::*;

fn samples_of(wav: &WavParts) -> Vec<i16> {
    wav.data
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| i16::from_le_bytes([pair[0], pair[1]]))
        .collect()
}

fn every_code() -> Vec<u8> {
    (0..=255).collect()
}

#[test]
fn mulaw_decodes_to_the_standard_levels() {
    let wav = to_wav(&au_file(AU_MULAW, 8_000, 1, &every_code(), &[]), "au").unwrap();
    let levels = samples_of(&wav);
    assert_eq!((wav.rate, wav.channels, wav.bits), (8_000, 1, 16));
    assert_eq!(levels.len(), 256);
    assert_eq!(levels[0xFF], 0);
    assert_eq!(levels[0x7F], 0);
    assert_eq!(levels[0x00], -32_124);
    assert_eq!(levels[0x80], 32_124);
    assert_eq!(levels[0xFE], 8);
    assert_eq!(levels[0x7E], -8);
}

#[test]
fn alaw_decodes_to_the_standard_levels() {
    let wav = to_wav(&au_file(AU_ALAW, 8_000, 1, &every_code(), &[]), "au").unwrap();
    let levels = samples_of(&wav);
    assert_eq!(levels[0xD5], 8);
    assert_eq!(levels[0x55], -8);
    assert_eq!(levels[0xAA], 32_256);
    assert_eq!(levels[0x2A], -32_256);
}

#[test]
fn mulaw_survives_a_trip_through_pcm_except_negative_zero() {
    let codes = every_code();
    let wav = convert_to(
        &au_file(AU_MULAW, 8_000, 1, &codes, &[]),
        "au",
        OutputFormat::Wav,
    )
    .unwrap();
    let (au, _) =
        convert_with(&wav, "wav", OutputFormat::Au, au_options(AuEncoding::MuLaw)).unwrap();
    let parts = parse_au(&au);
    assert_eq!(parts.code, AU_MULAW);
    for (index, code) in parts.data.iter().enumerate() {
        let expected = if index == 0x7F { 0xFF } else { index as u8 };
        assert_eq!(*code, expected, "code {index:#04x}");
    }
}

#[test]
fn alaw_survives_a_trip_through_pcm_exactly() {
    let codes = every_code();
    let wav = convert_to(
        &au_file(AU_ALAW, 8_000, 1, &codes, &[]),
        "au",
        OutputFormat::Wav,
    )
    .unwrap();
    let (au, _) =
        convert_with(&wav, "wav", OutputFormat::Au, au_options(AuEncoding::ALaw)).unwrap();
    let parts = parse_au(&au);
    assert_eq!(parts.code, AU_ALAW);
    assert_eq!(parts.data, codes);
}

#[test]
fn encoding_stays_within_one_quantisation_step_of_the_input() {
    let samples: Vec<i16> = (-32_768_i32..32_768).step_by(7).map(|v| v as i16).collect();
    let pcm: Vec<u8> = samples.iter().flat_map(|v| v.to_le_bytes()).collect();
    let file = wav(8_000, 1, Depth::S16, &pcm);
    for (encoding, code) in [(AuEncoding::MuLaw, AU_MULAW), (AuEncoding::ALaw, AU_ALAW)] {
        let (au, _) = convert_with(&file, "wav", OutputFormat::Au, au_options(encoding)).unwrap();
        assert_eq!(parse_au(&au).code, code);
        let back = samples_of(&to_wav(&au, "au").unwrap());
        for (original, decoded) in samples.iter().zip(&back) {
            let error = (i32::from(*original) - i32::from(*decoded)).abs();
            let step = (i32::from(original.unsigned_abs()) / 16).max(16);
            assert!(error <= step + 8, "{encoding:?}: {original} -> {decoded}");
        }
    }
}

#[test]
fn multichannel_g711_keeps_every_channel() {
    let codes: Vec<u8> = (0..60).map(|index| (index * 37) as u8).collect();
    let wav = to_wav(&au_file(AU_MULAW, 8_000, 3, &codes, &[]), "au").unwrap();
    assert_eq!(wav.channels, 3);
    assert_eq!(samples_of(&wav).len(), 60);
}

#[test]
fn g711_output_from_a_deeper_source_reports_the_loss() {
    let file = wav(8_000, 1, Depth::S24, &signal(Depth::S24, 1, 200));
    let (_, report) = convert_with(
        &file,
        "wav",
        OutputFormat::Au,
        au_options(AuEncoding::MuLaw),
    )
    .unwrap();
    let notes: Vec<_> = report.notes.iter().map(|note| note.to_string()).collect();
    assert!(notes.iter().any(|note| note.contains("G.711")), "{notes:?}");
}

#[test]
fn au_to_au_changes_the_encoding_when_asked() {
    let file = au_file(AU_S16, 8_000, 1, &be(&signal(Depth::S16, 1, 64), 2), &[]);
    let (au, _) =
        convert_with(&file, "au", OutputFormat::Au, au_options(AuEncoding::ALaw)).unwrap();
    assert_eq!(parse_au(&au).code, AU_ALAW);
}

const REFERENCE_SAMPLES: [i16; 17] = [
    0, 1, -1, 100, -100, 1_000, -1_000, 8_000, -8_000, 32_000, 32_124, -32_124, 32_500, -32_500,
    32_635, 32_767, -32_768,
];
const MULAW_REFERENCE: [u8; 17] = [
    0xFF, 0xFF, 0x7E, 0xF2, 0x72, 0xCE, 0x4E, 0xA0, 0x20, 0x80, 0x80, 0x00, 0x80, 0x00, 0x80, 0x80,
    0x00,
];
const ALAW_REFERENCE: [u8; 17] = [
    0xD5, 0xD5, 0x55, 0xD3, 0x53, 0xFA, 0x7A, 0x8A, 0x0A, 0xAA, 0xAA, 0x2A, 0xAA, 0x2A, 0xAA, 0xAA,
    0x2A,
];

#[test]
fn encoding_matches_the_itu_reference_codes() {
    let pcm: Vec<u8> = REFERENCE_SAMPLES
        .iter()
        .flat_map(|sample| sample.to_le_bytes())
        .collect();
    let file = wav(8_000, 1, Depth::S16, &pcm);
    for (encoding, expected) in [
        (AuEncoding::MuLaw, MULAW_REFERENCE),
        (AuEncoding::ALaw, ALAW_REFERENCE),
    ] {
        let (au, _) = convert_with(&file, "wav", OutputFormat::Au, au_options(encoding)).unwrap();
        assert_eq!(parse_au(&au).data, expected, "{encoding:?}");
    }
}
