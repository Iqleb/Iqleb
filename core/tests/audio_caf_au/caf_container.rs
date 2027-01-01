use iqleb_core::OutputFormat;

use super::support::*;

const RATE: u32 = 44_100;

fn lpcm_payload(depth: Depth, wav_data: &[u8], little: bool) -> Vec<u8> {
    match (depth, little) {
        (Depth::U8, _) => sign_flipped(wav_data),
        (_, true) => wav_data.to_vec(),
        (depth, false) => be(wav_data, depth.bytes()),
    }
}

#[test]
fn linear_pcm_in_either_byte_order_converts_to_wav_exactly() {
    for depth in [
        Depth::U8,
        Depth::S16,
        Depth::S24,
        Depth::S32,
        Depth::F32,
        Depth::F64,
    ] {
        for little in [true, false] {
            for channels in [1_u32, 2, 4] {
                let samples = signal(depth, channels as usize, 311);
                let float = matches!(depth, Depth::F32 | Depth::F64);
                let flags = if float { CAF_FLOAT } else { 0 } | if little { CAF_LITTLE } else { 0 };
                let file = caf_pcm(
                    RATE,
                    channels,
                    depth.bytes() as u32 * 8,
                    flags,
                    &lpcm_payload(depth, &samples, little),
                    &[],
                );
                let wav = to_wav(&file, "caf").unwrap();
                assert_eq!(wav.data, samples, "{depth:?} little={little} ch={channels}");
                assert_eq!((wav.rate, u32::from(wav.channels)), (RATE, channels));
            }
        }
    }
}

#[test]
fn every_wav_depth_survives_a_trip_through_caf() {
    for depth in [
        Depth::U8,
        Depth::S16,
        Depth::S24,
        Depth::S32,
        Depth::F32,
        Depth::F64,
    ] {
        let samples = signal(depth, 2, 509);
        let file = wav(RATE, 2, depth, &samples);
        let caf = convert_to(&file, "wav", OutputFormat::Caf).unwrap();
        let parts = parse_caf(&caf);
        assert_eq!(&parts.chunks[..], [*b"desc", *b"data"]);
        assert_eq!(parts.data_size as usize, parts.data.len() + 4);
        assert_eq!(parts.data, lpcm_payload(depth, &samples, true));
        assert_eq!(&parts.desc[8..12], b"lpcm");
        assert_eq!(to_wav(&caf, "caf").unwrap().data, samples, "{depth:?}");
    }
}

#[test]
fn a_caf_file_converts_to_flac_and_aiff_without_changing_a_sample() {
    let samples = signal(Depth::S24, 2, 4_000);
    let file = caf_pcm(48_000, 2, 24, CAF_LITTLE, &samples, &[]);
    for to in [OutputFormat::Flac, OutputFormat::Aiff, OutputFormat::Au] {
        let output = convert_to(&file, "caf", to).unwrap();
        assert_eq!(
            to_wav(&output, extension(to)).unwrap().data,
            samples,
            "{to:?}"
        );
    }
}

#[test]
fn an_unknown_data_size_reads_to_the_end_of_the_file() {
    let samples = signal(Depth::S16, 2, 200);
    let desc = caf_desc(f64::from(RATE), b"lpcm", CAF_LITTLE, 4, 1, 2, 16);
    let mut body = 0_u32.to_be_bytes().to_vec();
    body.extend(&samples);
    let file = caf_file(&[caf_chunk(b"desc", &desc), caf_sized(b"data", -1, &body)]);
    assert_eq!(to_wav(&file, "caf").unwrap().data, samples);
}

#[test]
fn chunks_after_the_data_are_read_and_unknown_chunks_are_skipped() {
    let samples = signal(Depth::S16, 1, 100);
    let desc = caf_desc(f64::from(RATE), b"lpcm", CAF_LITTLE, 2, 1, 1, 16);
    let file = caf_file(&[
        caf_chunk(b"desc", &desc),
        caf_chunk(b"free", &[0; 13]),
        caf_data(&samples),
        caf_chunk(b"zzzz", b"later"),
        caf_info(&[("title", "After the data")]),
    ]);
    let flac = convert_to(&file, "caf", OutputFormat::Flac).unwrap();
    let tags = flac_tags(&flac);
    assert_eq!(tags, ["TITLE=After the data"]);
}

#[test]
fn the_info_chunk_carries_tags_in_both_directions() {
    let info = caf_info(&[
        ("title", "Memo"),
        ("artist", "Me"),
        ("album", "Notes"),
        ("genre", "Speech"),
        ("comments", "first"),
        ("year", "2019"),
        ("track number", "3/8"),
        ("tempo", "120"),
    ]);
    let samples = signal(Depth::S16, 1, 100);
    let file = caf_pcm(RATE, 1, 16, CAF_LITTLE, &samples, &[info]);
    let caf = convert_to(
        &convert_to(&file, "caf", OutputFormat::Flac).unwrap(),
        "flac",
        OutputFormat::Caf,
    )
    .unwrap();
    let parts = parse_caf(&caf);
    for pair in [
        ("title", "Memo"),
        ("artist", "Me"),
        ("album", "Notes"),
        ("genre", "Speech"),
        ("comments", "first"),
        ("year", "2019"),
        ("track number", "3/8"),
    ] {
        assert!(
            parts
                .info
                .iter()
                .any(|(k, v)| (k.as_str(), v.as_str()) == pair),
            "{pair:?}: {:?}",
            parts.info
        );
    }
}

#[test]
fn a_tagless_conversion_writes_no_info_chunk() {
    let file = wav(RATE, 1, Depth::S16, &signal(Depth::S16, 1, 32));
    let caf = convert_to(&file, "wav", OutputFormat::Caf).unwrap();
    assert!(!parse_caf(&caf).chunks.contains(b"info"));
}

#[test]
fn a_fractional_sample_rate_is_refused() {
    let desc = caf_desc(44_100.5, b"lpcm", CAF_LITTLE, 2, 1, 1, 16);
    let file = caf_file(&[caf_chunk(b"desc", &desc), caf_data(&[0; 8])]);
    assert!(to_wav(&file, "caf").is_err());
}

#[test]
fn ffmpeg_metadata_in_caf_reaches_flac_with_numbers_and_totals() {
    let info = caf_info(&[
        ("track", "3/9"),
        ("date", "2019-08-12"),
        ("album_artist", "José"),
        ("disc", "1/2"),
    ]);
    let samples = signal(Depth::S16, 1, 100);
    let file = caf_pcm(RATE, 1, 16, CAF_LITTLE, &samples, &[info]);
    let tags = flac_tags(&convert_to(&file, "caf", OutputFormat::Flac).unwrap());
    for expected in [
        "TRACKNUMBER=3",
        "TRACKTOTAL=9",
        "DATE=2019",
        "ALBUMARTIST=José",
        "DISCNUMBER=1",
        "DISCTOTAL=2",
    ] {
        assert!(
            tags.iter().any(|tag| tag == expected),
            "{expected}: {tags:?}"
        );
    }
}

#[test]
fn caf_native_keys_win_over_aliases_in_either_order() {
    for mut fields in [
        [("date", "2017"), ("year", "2018")],
        [("track", "7"), ("track number", "8")],
    ] {
        let expected = if fields[0].0 == "date" {
            "DATE=2018"
        } else {
            "TRACKNUMBER=8"
        };
        for _ in 0..2 {
            let samples = signal(Depth::S16, 1, 100);
            let file = caf_pcm(RATE, 1, 16, CAF_LITTLE, &samples, &[caf_info(&fields)]);
            assert_eq!(
                flac_tags(&convert_to(&file, "caf", OutputFormat::Flac).unwrap()),
                [expected]
            );
            fields.reverse();
        }
    }
}
