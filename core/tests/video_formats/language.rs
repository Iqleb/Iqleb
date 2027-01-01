use std::io::Cursor;
use std::path::Path;

use iqleb_core::inspect;
use iqleb_core::video::{
    muxer_for, open_demuxer, AudioParams, Codec, Container, ContainerInfo, Demuxer, Muxer, Packet,
    StreamConfig, StreamDetail, StreamInfo, Timebase, VideoLimits,
};

use super::support::*;

const LANGUAGES: [&str; 2] = ["fra", "deu"];
const ID_LANGUAGE: &[u8] = &[0x22, 0xB5, 0x9C];
const ID_LANGUAGE_BCP47: &[u8] = &[0x22, 0xB5, 0x9D];
const AVCC_TINY: &[u8] = &[
    1, 66, 0, 30, 0xFF, 0xE1, 0, 4, 0x67, 0x42, 0, 0x1E, 1, 0, 2, 0x68, 0xCE,
];

fn packed(code: &str) -> [u8; 2] {
    code.bytes()
        .fold(0_u16, |packed, letter| {
            packed << 5 | u16::from(letter - 0x60)
        })
        .to_be_bytes()
}

fn tagged_source(directory: &Path) -> std::path::PathBuf {
    let mut bytes = std::fs::read(fixture("mp4-h264-aac.mp4")).unwrap();
    let headers: Vec<usize> = bytes
        .windows(4)
        .enumerate()
        .filter(|(_, window)| window == b"mdhd")
        .map(|(at, _)| at)
        .collect();
    assert_eq!(headers.len(), LANGUAGES.len());
    for (at, code) in headers.into_iter().zip(LANGUAGES) {
        assert_eq!(bytes[at + 4], 0, "a version 0 media header");
        bytes[at + 24..at + 26].copy_from_slice(&packed(code));
    }
    let path = directory.join("tagged.mp4");
    std::fs::write(&path, bytes).unwrap();
    path
}

fn languages(path: &Path) -> Vec<Option<String>> {
    inspect(path, None)
        .unwrap()
        .video
        .expect("a video inspection")
        .streams
        .into_iter()
        .map(|stream| stream.language)
        .collect()
}

fn ebml_element(id: &[u8], body: &[u8]) -> Vec<u8> {
    let mut out = id.to_vec();
    out.push(0x01);
    out.extend_from_slice(&(body.len() as u64).to_be_bytes()[1..]);
    out.extend_from_slice(body);
    out
}

fn ebml_uint(id: &[u8], value: u64) -> Vec<u8> {
    let bytes = value.to_be_bytes();
    let skip = bytes.iter().position(|b| *b != 0).unwrap_or(7);
    ebml_element(id, &bytes[skip..])
}

fn simple_block(track: u8, time: i16, flags: u8, payload: &[u8]) -> Vec<u8> {
    let mut body = vec![0x80 | track];
    body.extend_from_slice(&time.to_be_bytes());
    body.push(flags);
    body.extend_from_slice(payload);
    ebml_element(&[0xA3], &body)
}

fn h264_track(number: u64, lang_elements: &[(&[u8], &[u8])]) -> Vec<u8> {
    let mut entry = ebml_uint(&[0xD7], number);
    entry.extend(ebml_uint(&[0x73, 0xC5], number));
    entry.extend(ebml_uint(&[0x83], 1));
    for (id, value) in lang_elements {
        entry.extend(ebml_element(id, value));
    }
    entry.extend(ebml_element(&[0x86], b"V_MPEG4/ISO/AVC"));
    entry.extend(ebml_element(&[0x63, 0xA2], AVCC_TINY));
    let mut video = ebml_uint(&[0xB0], 64);
    video.extend(ebml_uint(&[0xBA], 48));
    entry.extend(ebml_element(&[0xE0], &video));
    ebml_element(&[0xAE], &entry)
}

fn matroska_bytes(doc_type: &[u8], tracks: &[Vec<u8>], blocks: &[Vec<u8>]) -> Vec<u8> {
    let mut ebml = ebml_element(&[0x42, 0x82], doc_type);
    ebml.extend(ebml_uint(&[0x42, 0x87], 4));
    ebml.extend(ebml_uint(&[0x42, 0x85], 2));
    let info = ebml_element(
        &[0x15, 0x49, 0xA9, 0x66],
        &ebml_uint(&[0x2A, 0xD7, 0xB1], 1_000_000),
    );
    let tracks_body: Vec<u8> = tracks.iter().flat_map(|t| t.iter().copied()).collect();
    let tracks_el = ebml_element(&[0x16, 0x54, 0xAE, 0x6B], &tracks_body);
    let mut cluster_body = ebml_uint(&[0xE7], 0);
    for block in blocks {
        cluster_body.extend(block);
    }
    let cluster = ebml_element(&[0x1F, 0x43, 0xB6, 0x75], &cluster_body);
    let mut segment_body = info;
    segment_body.extend(tracks_el);
    segment_body.extend(cluster);
    let mut file = ebml_element(&[0x1A, 0x45, 0xDF, 0xA3], &ebml);
    file.extend(ebml_element(&[0x18, 0x53, 0x80, 0x67], &segment_body));
    file
}

fn h264_mkv(lang_elements: &[(&[u8], &[u8])]) -> Vec<u8> {
    let blocks = [
        simple_block(1, 0, 0x80, &[0, 0, 0, 2, 0x65, 0x88]),
        simple_block(1, 40, 0x80, &[0, 0, 0, 2, 0x65, 0x88]),
    ];
    matroska_bytes(b"matroska", &[h264_track(1, lang_elements)], &blocks)
}

fn vp9_opus_webm(video_langs: &[(&[u8], &[u8])], audio_langs: &[(&[u8], &[u8])]) -> Vec<u8> {
    let (info, packets) = read_all(
        &fixture("mkv-vp9-opus-chapters.mkv"),
        &VideoLimits::default(),
    )
    .unwrap();
    let video = info.streams[0].video().unwrap();
    let audio = info.streams[1].audio().unwrap();
    let v_pkt = packets
        .iter()
        .find(|p| p.stream == 0 && p.keyframe)
        .unwrap();
    let a_pkt = packets.iter().find(|p| p.stream == 1).unwrap();

    let mut v_entry = ebml_uint(&[0xD7], 1);
    v_entry.extend(ebml_uint(&[0x73, 0xC5], 1));
    v_entry.extend(ebml_uint(&[0x83], 1));
    for (id, val) in video_langs {
        v_entry.extend(ebml_element(id, val));
    }
    v_entry.extend(ebml_element(&[0x86], b"V_VP9"));
    let mut v_box = ebml_uint(&[0xB0], u64::from(video.width));
    v_box.extend(ebml_uint(&[0xBA], u64::from(video.height)));
    v_entry.extend(ebml_element(&[0xE0], &v_box));

    let mut a_entry = ebml_uint(&[0xD7], 2);
    a_entry.extend(ebml_uint(&[0x73, 0xC5], 2));
    a_entry.extend(ebml_uint(&[0x83], 2));
    for (id, val) in audio_langs {
        a_entry.extend(ebml_element(id, val));
    }
    a_entry.extend(ebml_element(&[0x86], b"A_OPUS"));
    a_entry.extend(ebml_element(
        &[0x63, 0xA2],
        &info.streams[1].config.codec_private,
    ));
    let mut a_box = ebml_element(&[0xB5], &f64::from(audio.sample_rate).to_be_bytes());
    a_box.extend(ebml_uint(&[0x9F], u64::from(audio.channels)));
    a_entry.extend(ebml_element(&[0xE1], &a_box));

    let blocks = [
        simple_block(1, 0, 0x80, &v_pkt.data),
        simple_block(2, 0, 0x80, &a_pkt.data),
    ];
    matroska_bytes(
        b"webm",
        &[
            ebml_element(&[0xAE], &v_entry),
            ebml_element(&[0xAE], &a_entry),
        ],
        &blocks,
    )
}

fn write_file(dir: &Path, name: &str, bytes: &[u8]) -> std::path::PathBuf {
    let path = dir.join(name);
    std::fs::write(&path, bytes).unwrap();
    path
}

fn read_vint(bytes: &[u8], pos: usize, keep_marker: bool) -> (u64, usize) {
    let first = bytes[pos];
    let len = first.leading_zeros() as usize + 1;
    let mut value = if keep_marker {
        u64::from(first)
    } else {
        u64::from(first) & (0xFF_u64 >> len)
    };
    for &b in &bytes[pos + 1..pos + len] {
        value = (value << 8) | u64::from(b);
    }
    (value, pos + len)
}

fn children(bytes: &[u8]) -> Vec<(u64, &[u8])> {
    let mut found = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        let (id, after_id) = read_vint(bytes, at, true);
        let (len, start) = read_vint(bytes, after_id, false);
        at = start + len as usize;
        found.push((id, &bytes[start..at]));
    }
    found
}

fn inside(bytes: &[u8], wanted: u64) -> impl Iterator<Item = &[u8]> {
    children(bytes)
        .into_iter()
        .filter(move |(id, _)| *id == wanted)
        .map(|(_, body)| body)
}

fn track_language_elements(path: &Path) -> Vec<Vec<(u32, String)>> {
    inside(&std::fs::read(path).unwrap(), 0x1853_8067)
        .flat_map(|segment| inside(segment, 0x1654_AE6B))
        .flat_map(|tracks| inside(tracks, 0xAE))
        .map(|entry| {
            children(entry)
                .into_iter()
                .filter(|(id, _)| matches!(id, 0x22_B59C | 0x22_B59D))
                .map(|(id, body)| (id as u32, String::from_utf8_lossy(body).into_owned()))
                .collect()
        })
        .collect()
}

fn min_open_memory_budget(path: &Path) -> usize {
    let mut low = 1_usize;
    let mut high = 65_536_usize;
    while low < high {
        let mid = low + (high - low) / 2;
        let limits = VideoLimits {
            memory_bytes: Some(mid),
            ..VideoLimits::default()
        };
        if open_demuxer(path, &limits).is_ok() {
            high = mid;
        } else {
            low = mid + 1;
        }
    }
    low
}

#[test]
fn the_language_of_each_stream_survives_mkv_mp4_and_mov() {
    let directory = tempfile::tempdir().unwrap();
    let expected: Vec<Option<String>> = LANGUAGES
        .iter()
        .map(|code| Some((*code).to_string()))
        .collect();
    let source = tagged_source(directory.path());
    assert_eq!(languages(&source), expected);
    let mkv = remux(&source, Container::Mkv);
    mkv.result.as_ref().unwrap();
    assert_eq!(languages(&mkv.output), expected);
    let mp4 = remux(&mkv.output, Container::Mp4);
    mp4.result.as_ref().unwrap();
    assert_eq!(languages(&mp4.output), expected);
    let mov = remux(&mp4.output, Container::Mov);
    mov.result.as_ref().unwrap();
    assert_eq!(languages(&mov.output), expected);
}

#[test]
fn a_stream_without_a_language_reports_none_in_mp4_and_mov() {
    let source = fixture("mp4-h264-aac.mp4");
    let mov = remux(&source, Container::Mov);
    mov.result.as_ref().unwrap();
    assert_eq!(languages(&source), languages(&mov.output));
}

#[test]
fn matroska_track_with_only_bcp47_language_reports_it_instead_of_english() {
    let dir = tempfile::tempdir().unwrap();
    let fr = write_file(
        dir.path(),
        "fr.mkv",
        &h264_mkv(&[(ID_LANGUAGE_BCP47, b"fr-CA")]),
    );
    assert_eq!(languages(&fr), vec![Some("fr-CA".to_string())]);
    let ar = write_file(
        dir.path(),
        "ar.mkv",
        &h264_mkv(&[(ID_LANGUAGE_BCP47, b"ar")]),
    );
    assert_eq!(languages(&ar), vec![Some("ar".to_string())]);
    let webm = write_file(
        dir.path(),
        "bcp47.webm",
        &vp9_opus_webm(
            &[(ID_LANGUAGE_BCP47, b"fr-CA")],
            &[(ID_LANGUAGE_BCP47, b"ar")],
        ),
    );
    assert_eq!(
        languages(&webm),
        vec![Some("fr-CA".to_string()), Some("ar".to_string())]
    );
}

#[test]
fn matroska_bcp47_language_overrides_legacy_language_in_either_order() {
    let dir = tempfile::tempdir().unwrap();
    let legacy_first = write_file(
        dir.path(),
        "legacy_first.mkv",
        &h264_mkv(&[(ID_LANGUAGE, b"eng"), (ID_LANGUAGE_BCP47, b"fr-CA")]),
    );
    assert_eq!(languages(&legacy_first), vec![Some("fr-CA".to_string())]);
    let bcp47_first = write_file(
        dir.path(),
        "bcp47_first.mkv",
        &h264_mkv(&[(ID_LANGUAGE_BCP47, b"fr-CA"), (ID_LANGUAGE, b"eng")]),
    );
    assert_eq!(languages(&bcp47_first), vec![Some("fr-CA".to_string())]);

    for (name, elems) in [
        (
            "und_bcp47_after.mkv",
            vec![
                (ID_LANGUAGE, b"fra".as_slice()),
                (ID_LANGUAGE_BCP47, b"und".as_slice()),
            ],
        ),
        (
            "und_bcp47_before.mkv",
            vec![
                (ID_LANGUAGE_BCP47, b"UND".as_slice()),
                (ID_LANGUAGE, b"fra".as_slice()),
            ],
        ),
        (
            "empty_bcp47.mkv",
            vec![
                (ID_LANGUAGE, b"fra".as_slice()),
                (ID_LANGUAGE_BCP47, b"".as_slice()),
            ],
        ),
        (
            "und_bcp47_only.mkv",
            vec![(ID_LANGUAGE_BCP47, b"und".as_slice())],
        ),
        (
            "und_legacy_only.mkv",
            vec![(ID_LANGUAGE, b"und".as_slice())],
        ),
        ("empty_legacy_only.mkv", vec![(ID_LANGUAGE, b"".as_slice())]),
    ] {
        let path = write_file(dir.path(), name, &h264_mkv(&elems));
        assert_eq!(languages(&path), vec![None], "{name}");
    }

    let missing_both = write_file(dir.path(), "default.mkv", &h264_mkv(&[]));
    assert_eq!(languages(&missing_both), vec![Some("eng".to_string())]);
}

#[test]
fn matroska_bcp47_language_survives_remux_to_mp4_mov_mkv_and_webm() {
    let dir = tempfile::tempdir().unwrap();
    let mkv_src = write_file(
        dir.path(),
        "src.mkv",
        &h264_mkv(&[(ID_LANGUAGE_BCP47, b"fr-CA")]),
    );

    let to_mp4 = remux(&mkv_src, Container::Mp4);
    to_mp4.result.as_ref().unwrap();
    assert_eq!(languages(&to_mp4.output), vec![Some("fra".to_string())]);

    let to_mov = remux(&mkv_src, Container::Mov);
    to_mov.result.as_ref().unwrap();
    assert_eq!(languages(&to_mov.output), vec![Some("fra".to_string())]);

    let to_mkv = remux(&mkv_src, Container::Mkv);
    to_mkv.result.as_ref().unwrap();
    assert_eq!(languages(&to_mkv.output), vec![Some("fr-CA".to_string())]);
    assert_eq!(
        track_language_elements(&to_mkv.output),
        vec![vec![
            (0x22_B59C, "fra".to_string()),
            (0x22_B59D, "fr-CA".to_string()),
        ]]
    );

    let webm_src = write_file(
        dir.path(),
        "src.webm",
        &vp9_opus_webm(
            &[(ID_LANGUAGE_BCP47, b"fr-CA")],
            &[(ID_LANGUAGE_BCP47, b"ar")],
        ),
    );
    let to_webm = remux(&webm_src, Container::WebM);
    to_webm.result.as_ref().unwrap();
    assert_eq!(
        languages(&to_webm.output),
        vec![Some("fr-CA".to_string()), Some("ar".to_string())]
    );
    assert_eq!(
        track_language_elements(&to_webm.output),
        vec![
            vec![
                (0x22_B59C, "fra".to_string()),
                (0x22_B59D, "fr-CA".to_string()),
            ],
            vec![
                (0x22_B59C, "ara".to_string()),
                (0x22_B59D, "ar".to_string()),
            ],
        ]
    );

    let webm_to_mp4 = remux(&webm_src, Container::Mp4);
    webm_to_mp4.result.as_ref().unwrap();
    assert_eq!(
        languages(&webm_to_mp4.output),
        vec![Some("fra".to_string()), Some("ara".to_string())]
    );

    let plain_mkv = remux(&tagged_source(dir.path()), Container::Mkv);
    plain_mkv.result.as_ref().unwrap();
    assert_eq!(
        track_language_elements(&plain_mkv.output),
        vec![
            vec![(0x22_B59C, "fra".to_string())],
            vec![(0x22_B59C, "deu".to_string())],
        ]
    );

    let none_mkv = remux(&fixture("mp4-h264-aac.mp4"), Container::Mkv);
    none_mkv.result.as_ref().unwrap();
    assert_eq!(languages(&none_mkv.output), vec![None, None]);
    assert_eq!(
        track_language_elements(&none_mkv.output),
        vec![
            vec![(0x22_B59C, "und".to_string())],
            vec![(0x22_B59C, "und".to_string())],
        ]
    );
}

#[test]
fn bcp47_mapping_covers_deprecated_grandfathered_three_letter_and_unmappable_tags() {
    let cases: [(&str, Option<&str>, &str); 22] = [
        ("FR-ca", Some("fra"), "fra"),
        ("en", Some("eng"), "eng"),
        ("de", Some("deu"), "deu"),
        ("zh-Hans", Some("zho"), "zho"),
        ("iw-IL", Some("heb"), "heb"),
        ("in", Some("ind"), "ind"),
        ("ji", Some("yid"), "yid"),
        ("jw", Some("jav"), "jav"),
        ("mo", Some("ron"), "ron"),
        ("sh", Some("hbs"), "hbs"),
        ("i-klingon", Some("tlh"), "tlh"),
        ("art-lojban", Some("jbo"), "jbo"),
        ("no-bok", Some("nob"), "nob"),
        ("no-nyn", Some("nno"), "nno"),
        ("i-lux", Some("ltz"), "ltz"),
        ("zh-guoyu", Some("cmn"), "cmn"),
        ("yue-HK", Some("yue"), "yue"),
        ("gsw-CH", Some("gsw"), "gsw"),
        ("zxx", Some("zxx"), "zxx"),
        ("mul", Some("mul"), "mul"),
        ("fre-CA", Some("fre"), "fre"),
        ("x-custom", None, "und"),
    ];
    let dir = tempfile::tempdir().unwrap();
    for (idx, (tag, expected_mp4, expected_mkv_legacy)) in cases.into_iter().enumerate() {
        let src = write_file(
            dir.path(),
            &format!("case_{idx}.mkv"),
            &h264_mkv(&[(ID_LANGUAGE_BCP47, tag.as_bytes())]),
        );
        assert_eq!(languages(&src), vec![Some(tag.to_string())], "{tag}");
        let mp4 = remux(&src, Container::Mp4);
        mp4.result.as_ref().unwrap();
        assert_eq!(
            languages(&mp4.output),
            vec![expected_mp4.map(str::to_string)],
            "{tag} -> mp4"
        );
        let mkv = remux(&src, Container::Mkv);
        mkv.result.as_ref().unwrap();
        assert_eq!(
            languages(&mkv.output),
            vec![Some(tag.to_string())],
            "{tag} -> mkv"
        );
        let expected_elements = if tag.len() == 3 && tag.bytes().all(|b| b.is_ascii_lowercase()) {
            vec![vec![(0x22_B59C, expected_mkv_legacy.to_string())]]
        } else {
            vec![vec![
                (0x22_B59C, expected_mkv_legacy.to_string()),
                (0x22_B59D, tag.to_string()),
            ]]
        };
        assert_eq!(
            track_language_elements(&mkv.output),
            expected_elements,
            "{tag} -> mkv elements"
        );
    }
}

#[test]
fn matroska_bcp47_rejects_hostile_bytes_and_enforces_length_and_memory_bounds() {
    let dir = tempfile::tempdir().unwrap();
    let at_limit = format!("fr-{}", "a".repeat(125));
    assert_eq!(at_limit.len(), 128);
    let at_limit_path = write_file(
        dir.path(),
        "limit.mkv",
        &h264_mkv(&[(ID_LANGUAGE_BCP47, at_limit.as_bytes())]),
    );
    assert_eq!(languages(&at_limit_path), vec![Some(at_limit)]);
    let to_mp4 = remux(&at_limit_path, Container::Mp4);
    to_mp4.result.as_ref().unwrap();
    assert_eq!(languages(&to_mp4.output), vec![Some("fra".to_string())]);

    let over_limit = format!("fr-{}", "a".repeat(126));
    assert_eq!(over_limit.len(), 129);
    let over_limit_path = write_file(
        dir.path(),
        "over.mkv",
        &h264_mkv(&[(ID_LANGUAGE_BCP47, over_limit.as_bytes())]),
    );
    assert_eq!(languages(&over_limit_path), vec![None]);

    let nul_padded = write_file(
        dir.path(),
        "nul.mkv",
        &h264_mkv(&[(ID_LANGUAGE_BCP47, b"fr-CA\0\0\0")]),
    );
    assert_eq!(languages(&nul_padded), vec![Some("fr-CA".to_string())]);

    let hostile: [&[u8]; 8] = [
        b"fr\x1b[31m",
        b"fr\n",
        b"fr\xff",
        b"fr ca",
        b"-fr",
        b"fr-",
        b"fr--ca",
        b"-",
    ];
    for (idx, payload) in hostile.into_iter().enumerate() {
        let path = write_file(
            dir.path(),
            &format!("hostile_{idx}.mkv"),
            &h264_mkv(&[(ID_LANGUAGE, b"eng"), (ID_LANGUAGE_BCP47, payload)]),
        );
        assert_eq!(languages(&path), vec![None], "hostile case {idx}");
    }

    let huge = vec![b'a'; 1 << 20];
    let huge_path = write_file(
        dir.path(),
        "huge.mkv",
        &h264_mkv(&[(ID_LANGUAGE_BCP47, &huge)]),
    );
    let demuxer = open_demuxer(
        &huge_path,
        &VideoLimits {
            memory_bytes: Some(64 << 10),
            ..VideoLimits::default()
        },
    )
    .unwrap();
    assert_eq!(demuxer.info().streams[0].config.language, None);

    let und_path = write_file(dir.path(), "und.mkv", &h264_mkv(&[(ID_LANGUAGE, b"und")]));
    let budget_und = min_open_memory_budget(&und_path);
    let budget_128 = min_open_memory_budget(&at_limit_path);
    assert!(
        budget_128 >= budget_und + 128,
        "expected {budget_128} >= {budget_und} + 128"
    );
}

fn mux_audio_with_language(target: Container, language: Option<&str>) -> Vec<u8> {
    let mut muxer = muxer_for(target).unwrap();
    let info = ContainerInfo {
        container: target.name().to_string(),
        streams: vec![StreamInfo {
            codec: Codec::Mp3,
            timebase: Timebase {
                num: 1,
                den: 48_000,
            },
            bitrate_bps: None,
            declared_packets: Some(1),
            edit_list: Vec::new(),
            detail: StreamDetail::Audio(AudioParams {
                sample_rate: 48_000,
                channels: 2,
            }),
            config: StreamConfig {
                language: language.map(str::to_string),
                ..StreamConfig::default()
            },
        }],
        ..ContainerInfo::default()
    };
    let mut sink = Cursor::new(Vec::new());
    muxer.begin(&mut sink, &info).unwrap();
    muxer
        .write_packet(
            &mut sink,
            &Packet {
                stream: 0,
                pts: Some(0),
                dts: Some(0),
                duration: 1152,
                keyframe: true,
                data: vec![0xFF, 0xFB, 0x90, 0x00],
            },
        )
        .unwrap();
    muxer.finish(&mut sink).unwrap();
    sink.into_inner()
}

#[test]
fn muxers_handle_empty_und_and_uppercase_tags_cleanly() {
    let dir = tempfile::tempdir().unwrap();
    for (name, input, expected_mkv) in [
        ("empty.mkv", Some(""), vec![(0x22_B59C, "und".to_string())]),
        (
            "und_upper.mkv",
            Some("UND"),
            vec![(0x22_B59C, "und".to_string())],
        ),
        (
            "fra_lower.mkv",
            Some("fra"),
            vec![(0x22_B59C, "fra".to_string())],
        ),
        (
            "fra_upper.mkv",
            Some("FRA"),
            vec![
                (0x22_B59C, "fra".to_string()),
                (0x22_B59D, "FRA".to_string()),
            ],
        ),
    ] {
        let path = write_file(
            dir.path(),
            name,
            &mux_audio_with_language(Container::Mkv, input),
        );
        assert_eq!(track_language_elements(&path), vec![expected_mkv], "{name}");
    }

    for (name, input, expected_mp4) in [
        ("empty.mp4", Some(""), None),
        ("und_upper.mp4", Some("UND"), None),
        ("fra_upper.mp4", Some("FRA"), Some("fra".to_string())),
        ("fr_ca.mp4", Some("fr-CA"), Some("fra".to_string())),
    ] {
        let path = write_file(
            dir.path(),
            name,
            &mux_audio_with_language(Container::Mp4, input),
        );
        assert_eq!(languages(&path), vec![expected_mp4], "{name}");
    }
}
