use iqleb_core::audio::AudioOptions;
use iqleb_core::OutputFormat;

use super::support::*;

const RATE: u32 = 22_050;

fn depth_of(code: u32) -> Depth {
    match code {
        AU_S8 => Depth::U8,
        AU_S16 => Depth::S16,
        AU_S24 => Depth::S24,
        AU_S32 => Depth::S32,
        AU_F32 => Depth::F32,
        _ => Depth::F64,
    }
}

fn au_payload(code: u32, wav_data: &[u8]) -> Vec<u8> {
    match code {
        AU_S8 => sign_flipped(wav_data),
        other => be(wav_data, depth_of(other).bytes()),
    }
}

const CODES: [u32; 6] = [AU_S8, AU_S16, AU_S24, AU_S32, AU_F32, AU_F64];

#[test]
fn every_au_sample_encoding_converts_to_wav_exactly() {
    for code in CODES {
        for channels in [1_u32, 2, 6] {
            let depth = depth_of(code);
            let samples = signal(depth, channels as usize, 300);
            let file = au_file(code, RATE, channels, &au_payload(code, &samples), &[]);
            let wav = to_wav(&file, "au").unwrap();
            assert_eq!(wav.data, samples, "code {code}, {channels} channels");
            assert_eq!(wav.rate, RATE);
            assert_eq!(u32::from(wav.channels), channels);
            assert_eq!(usize::from(wav.bits), depth.bytes() * 8);
        }
    }
}

#[test]
fn the_snd_extension_is_read_as_au() {
    let samples = signal(Depth::S16, 1, 64);
    let file = au_file(AU_S16, 8_000, 1, &be(&samples, 2), &[]);
    assert_eq!(to_wav(&file, "snd").unwrap().data, samples);
}

#[test]
fn every_wav_depth_survives_a_trip_through_au() {
    for depth in [
        Depth::U8,
        Depth::S16,
        Depth::S24,
        Depth::S32,
        Depth::F32,
        Depth::F64,
    ] {
        for channels in [1_u16, 2, 5] {
            let samples = signal(depth, usize::from(channels), 257);
            let wav_file = wav(RATE, channels, depth, &samples);
            let au = convert_to(&wav_file, "wav", OutputFormat::Au).unwrap();
            let parts = parse_au(&au);
            assert_eq!(parts.rate, RATE);
            assert_eq!(parts.channels, u32::from(channels));
            assert_eq!(parts.size as usize, parts.data.len());
            assert_eq!(parts.data, au_payload(code_of(depth), &samples));
            assert_eq!(to_wav(&au, "au").unwrap().data, samples, "{depth:?}");
        }
    }
}

fn code_of(depth: Depth) -> u32 {
    CODES
        .into_iter()
        .find(|code| depth_of(*code) == depth)
        .unwrap()
}

#[test]
fn an_au_file_converts_to_flac_and_back_without_changing_a_sample() {
    let samples = signal(Depth::S24, 2, 5_000);
    let file = au_file(AU_S24, 48_000, 2, &be(&samples, 3), &[]);
    let flac = convert_to(&file, "au", OutputFormat::Flac).unwrap();
    assert_eq!(to_wav(&flac, "flac").unwrap().data, samples);
}

#[test]
fn an_unknown_data_size_reads_to_the_end_and_drops_a_partial_frame() {
    let samples = signal(Depth::S16, 2, 100);
    let mut payload = be(&samples, 2);
    payload.extend([0xAB, 0xCD, 0xEF]);
    let mut file = au_header(AU_S16, RATE, 2, 0xFFFF_FFFF, &[]);
    file.extend(payload);
    assert_eq!(to_wav(&file, "au").unwrap().data, samples);
}

#[test]
fn a_data_offset_past_the_header_skips_the_annotation_field() {
    let samples = signal(Depth::S16, 1, 40);
    let file = au_file(AU_S16, RATE, 1, &be(&samples, 2), b"hello\0\0\0");
    assert_eq!(to_wav(&file, "au").unwrap().data, samples);
}

#[test]
fn a_keyed_annotation_becomes_tags() {
    let notes = b"TITLE=Line check\nARTIST=Operator\nDATE=1994\nTRACKNUMBER=2/9\0\0";
    let file = au_file(AU_S16, RATE, 1, &be(&signal(Depth::S16, 1, 64), 2), notes);
    let flac = convert_to(&file, "au", OutputFormat::Flac).unwrap();
    let tags = flac_tags(&flac);
    for expected in [
        "TITLE=Line check",
        "ARTIST=Operator",
        "DATE=1994",
        "TRACKNUMBER=2",
        "TRACKTOTAL=9",
    ] {
        assert!(
            tags.iter().any(|tag| tag == expected),
            "{expected}: {tags:?}"
        );
    }
}

#[test]
fn a_plain_annotation_becomes_the_comment() {
    let file = au_file(
        AU_S16,
        RATE,
        1,
        &be(&signal(Depth::S16, 1, 64), 2),
        b"recorded on the bench\0\0\0",
    );
    let flac = convert_to(&file, "au", OutputFormat::Flac).unwrap();
    assert_eq!(flac_tags(&flac), ["COMMENT=recorded on the bench"]);
}

#[test]
fn tags_are_written_into_the_annotation_field_and_dropped_ones_are_reported() {
    let info = info_chunk(&[(b"INAM", "Song"), (b"IART", "Band"), (b"ICMT", "Take 3")]);
    let file = wav_with(RATE, 1, Depth::S16, &[info], &signal(Depth::S16, 1, 64));
    let (au, report) =
        convert_with(&file, "wav", OutputFormat::Au, AudioOptions::default()).unwrap();
    let notes = parse_au(&au).notes;
    for line in ["TITLE=Song", "ARTIST=Band", "COMMENT=Take 3"] {
        assert!(notes.lines().any(|found| found == line), "{line}: {notes}");
    }
    assert!(
        report.notes.iter().all(|note| !note.contains("dropped")),
        "{:?}",
        report.notes
    );
    let back = convert_to(&au, "au", OutputFormat::Flac).unwrap();
    let tags = flac_tags(&back);
    assert!(tags.contains(&"TITLE=Song".to_string()), "{tags:?}");
}

#[test]
fn a_file_without_tags_has_a_bare_header() {
    let file = wav(RATE, 1, Depth::S16, &signal(Depth::S16, 1, 64));
    let au = convert_to(&file, "wav", OutputFormat::Au).unwrap();
    assert_eq!(u32::from_be_bytes(au[4..8].try_into().unwrap()), 24);
}

#[test]
fn ffmpeg_metadata_in_au_keeps_the_track_and_total_as_numbers() {
    for (notes, expected) in [
        ("Track=3/9", "TRACKNUMBER=3"),
        ("Track=3/9\nTRACKNUMBER=4/9", "TRACKNUMBER=4"),
    ] {
        let samples = be(&signal(Depth::S16, 1, 64), 2);
        let file = au_file(AU_S16, RATE, 1, &samples, notes.as_bytes());
        let tags = flac_tags(&convert_to(&file, "au", OutputFormat::Flac).unwrap());
        assert_eq!(tags, [expected, "TRACKTOTAL=9"]);
    }
}
