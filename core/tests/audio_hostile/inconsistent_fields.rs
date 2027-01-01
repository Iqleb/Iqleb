use super::support::*;

const WAV_CHANNELS_AT: usize = 22;
const WAV_RATE_AT: usize = 24;
const WAV_ALIGN_AT: usize = 32;
const WAV_BITS_AT: usize = 34;

fn wav_field(at: usize, value: &[u8]) -> Vec<u8> {
    let mut file = wav_file(2, 300);
    file[at..at + value.len()].copy_from_slice(value);
    file
}

fn aiff_field(at: usize, value: &[u8]) -> Vec<u8> {
    let mut file = aiff_file(2, 300);
    let comm = file.windows(4).position(|w| w == b"COMM").unwrap() + 8;
    file[comm + at..comm + at + value.len()].copy_from_slice(value);
    file
}

fn kind(file: &[u8], extension: &str) -> &'static str {
    let to = targets(extension)[0];
    let outcome = convert_bytes(file, extension, to);
    let kind = outcome
        .result
        .as_ref()
        .map(|_| "converted")
        .unwrap_or_else(|e| e.kind());
    assert_eq!(outcome.left, [format!("in.{extension}")], "{kind}");
    kind
}

#[test]
fn wav_format_fields_that_contradict_each_other_are_refused() {
    let cases: [(&str, Vec<u8>); 6] = [
        (
            "zero channels",
            wav_field(WAV_CHANNELS_AT, &0_u16.to_le_bytes()),
        ),
        (
            "align not a channel multiple",
            wav_field(WAV_ALIGN_AT, &5_u16.to_le_bytes()),
        ),
        ("zero align", wav_field(WAV_ALIGN_AT, &0_u16.to_le_bytes())),
        (
            "bits above the sample size",
            wav_field(WAV_BITS_AT, &32_u16.to_le_bytes()),
        ),
        ("zero bits", wav_field(WAV_BITS_AT, &0_u16.to_le_bytes())),
        (
            "more channels than align bytes",
            wav_field(WAV_CHANNELS_AT, &9_u16.to_le_bytes()),
        ),
    ];
    for (name, file) in cases {
        assert_eq!(kind(&file, "wav"), "read-failed", "{name}");
    }
}

#[test]
fn a_wav_sample_rate_outside_the_supported_range_is_refused_with_the_rate_wording() {
    for rate in [0_u32, 1, 499, u32::MAX, 100_000_000] {
        let file = wav_field(WAV_RATE_AT, &rate.to_le_bytes());
        let to = targets("wav")[0];
        let error = convert_bytes(&file, "wav", to).result.unwrap_err();
        assert_eq!(refusal(&error), "audio-sample-rate", "{rate}");
    }
}

#[test]
fn a_wav_byte_rate_that_disagrees_with_the_format_does_not_change_the_samples() {
    let honest = convert_bytes(&wav_file(2, 300), "wav", iqleb_core::OutputFormat::Aiff);
    let mut file = wav_file(2, 300);
    file[28..32].copy_from_slice(&1_u32.to_le_bytes());
    let skewed = convert_bytes(&file, "wav", iqleb_core::OutputFormat::Aiff);
    assert_eq!(honest.output, skewed.output);
}

#[test]
fn a_truncated_or_contradictory_extensible_format_is_refused_or_converted_cleanly() {
    let mut extensible = fmt_body(44_100, 2, Depth::S16);
    extensible[..2].copy_from_slice(&0xFFFE_u16.to_le_bytes());
    extensible.extend(22_u16.to_le_bytes());
    extensible.extend(16_u16.to_le_bytes());
    extensible.extend(3_u32.to_le_bytes());
    extensible.extend([
        1, 0, 0, 0, 0, 0, 0x10, 0, 0x80, 0, 0, 0xAA, 0, 0x38, 0x9B, 0x71,
    ]);
    let data = signal(Depth::S16, 2, 100);
    let sound = wav_from_fmt(&extensible, &[], &data);
    assert_every_route_clean(&sound, "wav");

    let mut over = extensible.clone();
    over[18..20].copy_from_slice(&24_u16.to_le_bytes());
    assert_eq!(kind(&wav_from_fmt(&over, &[], &data), "wav"), "read-failed");

    let mut unknown = extensible.clone();
    unknown[24..26].copy_from_slice(&0x55_u16.to_le_bytes());
    assert_eq!(
        kind(&wav_from_fmt(&unknown, &[], &data), "wav"),
        "read-failed"
    );

    for cut in 16..extensible.len() {
        assert_every_route_clean(&wav_from_fmt(&extensible[..cut], &[], &data), "wav");
    }
}

#[test]
fn aiff_format_fields_that_contradict_each_other_are_refused() {
    let cases: [(&str, Vec<u8>); 3] = [
        ("zero channels", aiff_field(0, &0_u16.to_be_bytes())),
        ("zero bits", aiff_field(6, &0_u16.to_be_bytes())),
        (
            "no whole bytes per sample",
            aiff_field(6, &40_u16.to_be_bytes()),
        ),
    ];
    for (name, file) in cases {
        assert!(
            ["read-failed", "audio-refused"].contains(&kind(&file, "aiff")),
            "{name}"
        );
    }
}

#[test]
fn an_aiff_extended_rate_that_is_not_a_usable_whole_number_is_refused() {
    let cases: [(&str, [u8; 10]); 6] = [
        ("infinity", [0x7F, 0xFF, 0x80, 0, 0, 0, 0, 0, 0, 0]),
        ("negative", [0xC0, 0x0E, 0xAC, 0x44, 0, 0, 0, 0, 0, 0]),
        ("fraction", [0x40, 0x0E, 0xAC, 0x44, 0, 0, 0, 0, 0, 1]),
        ("zero", [0; 10]),
        ("below one", [0x3F, 0xFE, 0x80, 0, 0, 0, 0, 0, 0, 0]),
        (
            "beyond u32",
            [0x40, 0x30, 0xFF, 0xFF, 0xFF, 0xFF, 0, 0, 0, 0],
        ),
    ];
    for (name, rate) in cases {
        let kind = kind(&aiff_field(8, &rate), "aiff");
        assert!(
            ["read-failed", "audio-sample-rate", "audio-refused"].contains(&kind),
            "{name}: {kind}"
        );
    }
}

fn streaminfo(edit: impl FnOnce(u64) -> u64) -> Vec<u8> {
    with_flac_streaminfo(flac_file(2, 3_000), edit)
}

#[test]
fn a_flac_streaminfo_with_impossible_values_is_refused() {
    let cases: [(&str, Vec<u8>); 3] = [
        ("zero rate", streaminfo(|p| p & ((1 << 44) - 1))),
        (
            "three-bit samples",
            streaminfo(|p| p & !(31 << 36) | (2 << 36)),
        ),
        (
            "rate above the format maximum",
            streaminfo(|p| p & ((1 << 44) - 1) | (0xF_FFFF << 44)),
        ),
    ];
    for (name, file) in cases {
        let kind = kind(&file, "flac");
        assert!(
            kind == "read-failed" || kind == "audio-refused",
            "{name}: {kind}"
        );
    }
}

#[test]
fn a_flac_whose_frames_disagree_with_its_streaminfo_is_refused() {
    let cases: [(&str, Vec<u8>); 3] = [
        ("one channel", streaminfo(|p| p & !(7 << 41))),
        (
            "eight-bit samples",
            streaminfo(|p| p & !(31 << 36) | (7 << 36)),
        ),
        ("six channels", streaminfo(|p| p & !(7 << 41) | (5 << 41))),
    ];
    for (name, file) in cases {
        assert_eq!(kind(&file, "flac"), "read-failed", "{name}");
    }
}

#[test]
fn a_flac_streaminfo_rate_that_frames_inherit_changes_only_the_declared_rate() {
    let file = streaminfo(|p| p & ((1 << 44) - 1) | (48_000 << 44));
    let outcome = convert_bytes(&file, "flac", iqleb_core::OutputFormat::Wav);
    assert_eq!(parse_wav(&outcome.output.unwrap()).rate, 48_000);
}

#[test]
fn a_flac_streaminfo_with_a_maximum_block_smaller_than_its_frames_is_refused() {
    let mut file = flac_file(2, 3_000);
    file[10..12].copy_from_slice(&16_u16.to_be_bytes());
    assert_eq!(kind(&file, "flac"), "read-failed");
    file[10..12].copy_from_slice(&15_u16.to_be_bytes());
    assert_eq!(kind(&file, "flac"), "read-failed");
}

#[test]
fn a_flac_streaminfo_that_is_not_34_bytes_is_refused() {
    let mut file = flac_file(2, 3_000);
    for size in [0_u32, 33, 35, 0xFF_FFFF] {
        file[5..8].copy_from_slice(&size.to_be_bytes()[1..]);
        assert_eq!(kind(&file, "flac"), "read-failed", "{size}");
    }
}
