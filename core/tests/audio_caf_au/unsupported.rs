use iqleb_core::OutputFormat;

use super::support::*;

fn message_of(file: &[u8], extension_in: &str) -> String {
    let error = convert_bytes(file, extension_in, OutputFormat::Wav)
        .result
        .expect_err("converted");
    assert!(is_clean(&error), "{}", error.kind());
    error.to_string()
}

const SUPPORTED_AU: [u32; 8] = [1, 2, 3, 4, 5, 6, 7, 27];

#[test]
fn every_au_encoding_code_outside_the_supported_set_is_refused_by_number_or_name() {
    for code in (0..=300).chain([1 << 16, 1 << 31, u32::MAX - 1, u32::MAX]) {
        if SUPPORTED_AU.contains(&code) {
            continue;
        }
        let message = message_of(&au_file(code, 8_000, 1, &[0; 32], &[]), "au");
        let named = match code {
            23 => "G.721 ADPCM",
            24 => "G.722 ADPCM",
            25 => "G.723 3-bit ADPCM",
            26 => "G.723 5-bit ADPCM",
            other => &format!("AU encoding {other}"),
        };
        assert!(message.contains(named), "{code}: {message}");
    }
}

#[test]
fn every_supported_au_encoding_converts() {
    for code in SUPPORTED_AU {
        let file = au_file(code, 8_000, 1, &[0; 64], &[]);
        assert!(
            convert_bytes(&file, "au", OutputFormat::Wav).result.is_ok(),
            "{code}"
        );
    }
}

fn caf_kind(kind: &[u8; 4]) -> Vec<u8> {
    let desc = caf_desc(44_100.0, kind, 0, 0, 1024, 2, 0);
    caf_file(&[caf_chunk(b"desc", &desc), caf_data(&[0; 64])])
}

#[test]
fn every_caf_codec_that_is_not_pcm_flac_or_alac_is_refused_by_its_four_letters() {
    for kind in [
        b"ima4",
        b"ulaw",
        b"alaw",
        b"MAC3",
        b"MAC6",
        b"QDMC",
        b"QDM2",
        b"Qclp",
        b"agsm",
        b"dvi ",
        b".mp1",
        b".mp2",
        b"ac-3",
        b"ec-3",
        b"opus",
        b"iLBC",
        b"gsm ",
        b"dvvc",
        b"lpc ",
        b"LPCM",
        b"    ",
        b"fLaC",
        b"ALAC",
        b"\0\0\0\0",
        b"\xFF\xFF\xFF\xFF",
    ] {
        let message = message_of(&caf_kind(kind), "caf");
        assert!(
            message.contains(&format!(
                "'{}' audio in a CAF file",
                String::from_utf8_lossy(kind)
            )),
            "{kind:?}: {message}"
        );
    }
}

#[test]
fn aac_in_caf_is_refused_with_its_reason() {
    for kind in [b"aac ", b"aach", b"aacp"] {
        let message = message_of(&caf_kind(kind), "caf");
        assert!(message.contains("AAC audio in a CAF file"), "{message}");
        assert!(message.contains("patent"), "{message}");
    }
}

#[test]
fn the_wording_of_a_caf_codec_refusal_lists_the_codecs_that_convert() {
    let message = message_of(&caf_kind(b"ima4"), "caf");
    assert!(
        message.contains("only linear PCM, FLAC, ALAC and MP3 CAF files convert"),
        "{message}"
    );
}

#[test]
fn linear_pcm_with_a_depth_or_float_flag_that_does_not_exist_is_refused() {
    for (flags, bits) in [
        (CAF_FLOAT | CAF_LITTLE, 8),
        (CAF_FLOAT | CAF_LITTLE, 16),
        (CAF_FLOAT | CAF_LITTLE, 24),
        (CAF_LITTLE, 64),
        (CAF_LITTLE, 0),
        (CAF_LITTLE, 1),
        (CAF_LITTLE, 7),
        (CAF_LITTLE, 9),
        (CAF_LITTLE, 20),
        (CAF_LITTLE, 33),
        (CAF_LITTLE, 255),
        (CAF_LITTLE, u32::MAX),
        (CAF_FLOAT, u32::MAX),
    ] {
        let desc = caf_desc(44_100.0, b"lpcm", flags, 8, 1, 2, bits);
        let file = caf_file(&[caf_chunk(b"desc", &desc), caf_data(&[0; 64])]);
        let message = message_of(&file, "caf");
        assert!(
            message.contains("-bit samples") || message.contains("not packed"),
            "{flags} {bits}: {message}"
        );
    }
}

#[test]
fn odd_linear_pcm_layouts_are_refused() {
    let packed = caf_desc(44_100.0, b"lpcm", CAF_LITTLE, 8, 1, 2, 24);
    let file = caf_file(&[caf_chunk(b"desc", &packed), caf_data(&[0; 64])]);
    assert!(message_of(&file, "caf").contains("not packed one frame per packet"));
    let odd = caf_desc(44_100.0, b"lpcm", CAF_LITTLE, 4, 1, 2, 12);
    let file = caf_file(&[caf_chunk(b"desc", &odd), caf_data(&[0; 60])]);
    assert!(message_of(&file, "caf").contains("12-bit samples"));
    let wide = caf_desc(44_100.0, b"lpcm", CAF_LITTLE, 16, 1, 2, 64);
    let file = caf_file(&[caf_chunk(b"desc", &wide), caf_data(&[0; 64])]);
    assert!(message_of(&file, "caf").contains("64-bit samples"));
}

#[test]
fn linear_pcm_flags_that_mean_nothing_to_the_reader_are_ignored_or_refused_cleanly() {
    for flags in [0, 4, 8, 0x10, 0xFF, 0xFFFF_FFF0, u32::MAX] {
        let desc = caf_desc(44_100.0, b"lpcm", flags, 4, 1, 2, 16);
        let file = caf_file(&[caf_chunk(b"desc", &desc), caf_data(&[0; 64])]);
        assert_converted_or_refused(
            &convert_bytes(&file, "caf", OutputFormat::Wav),
            "caf",
            OutputFormat::Wav,
        );
    }
}

#[test]
fn caf_versions_other_than_one_are_refused() {
    for version in [0_u16, 2, 0x100, u16::MAX] {
        let mut file = caf_pcm(44_100, 1, 16, CAF_LITTLE, &[0; 8], &[]);
        file[4..6].copy_from_slice(&version.to_be_bytes());
        assert!(message_of(&file, "caf").contains(&format!("CAF version {version}")));
    }
}

#[test]
fn a_file_that_names_a_different_container_is_refused_by_the_reader_of_its_extension() {
    let samples = signal(Depth::S16, 1, 64);
    let wav = wav(8_000, 1, Depth::S16, &samples);
    for extension_in in ["caf", "au"] {
        let message = message_of(&wav, extension_in);
        assert!(
            message.contains("caff marker") || message.contains(".snd marker"),
            "{message}"
        );
    }
}
