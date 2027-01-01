use std::io::Write;

use super::*;

fn element(id: u32, body: &[u8]) -> Vec<u8> {
    let mut out: Vec<u8> = id
        .to_be_bytes()
        .into_iter()
        .skip_while(|byte| *byte == 0)
        .collect();
    out.extend((body.len() as u64 | 1 << 56).to_be_bytes());
    out.extend(body);
    out
}

fn tag(name: &str, value: &str) -> Vec<u8> {
    let pair = [
        element(TAG_NAME, name.as_bytes()),
        element(TAG_STRING, value.as_bytes()),
    ];
    element(TAG, &element(SIMPLE_TAG, &pair.concat()))
}

fn tags(pairs: &[(&str, &str)]) -> Vec<u8> {
    let body: Vec<_> = pairs.iter().map(|(name, value)| tag(name, value)).collect();
    element(TAGS, &body.concat())
}

fn titles(values: &[&str]) -> Vec<u8> {
    let body: Vec<_> = values
        .iter()
        .map(|value| element(TITLE, value.as_bytes()))
        .collect();
    element(INFO, &body.concat())
}

fn track(number: u8, kind: u8) -> Vec<u8> {
    let body = [
        element(TRACK_NUMBER, &[number]),
        element(TRACK_TYPE, &[kind]),
    ];
    element(TRACK_ENTRY, &body.concat())
}

fn try_open(parts: &[Vec<u8>], limits: &VideoLimits) -> Result<MatroskaDemuxer, CodecError> {
    let file = [
        element(EBML, &element(DOC_TYPE, b"matroska")),
        element(SEGMENT, &parts.concat()),
    ];
    let mut staged = tempfile::NamedTempFile::new().unwrap();
    staged.write_all(&file.concat()).unwrap();
    MatroskaDemuxer::open(staged.path(), limits)
}

fn open(parts: &[Vec<u8>]) -> MatroskaDemuxer {
    try_open(parts, &VideoLimits::default()).unwrap()
}

fn metadata(parts: &[Vec<u8>]) -> Vec<(String, String)> {
    let mut parts = parts.to_vec();
    parts.push(element(TRACKS, &track(1, 0x11)));
    open(&parts).info.metadata
}

fn pairs(expected: &[(&str, &str)]) -> Vec<(String, String)> {
    expected
        .iter()
        .map(|(name, value)| (name.to_string(), value.to_string()))
        .collect()
}

fn matroska_reader_family(seed: usize, n: usize) -> Vec<Vec<u8>> {
    let names: Vec<_> = (0..n).map(|at| format!("n{}", at * (seed + 1))).collect();
    let fields: Vec<_> = names.iter().map(|name| (name.as_str(), "v")).collect();
    let mut parts = match seed {
        0 => vec![titles(&vec!["t"; n]), tags(&fields)],
        1 => vec![tags(&fields), titles(&vec!["t"; n])],
        _ => fields
            .iter()
            .flat_map(|field| [titles(&["t"]), tags(&[*field])])
            .collect(),
    };
    let seek = [
        element(SEEK_ID, &CHAPTERS.to_be_bytes()),
        element(SEEK_POSITION, &[0]),
    ];
    parts.push(element(SEEK_HEAD, &element(SEEK, &seek.concat()).repeat(n)));
    let entries: Vec<_> = (0..n).map(|_| track(1, 0x11)).collect();
    parts.push(element(TRACKS, &entries.concat()));
    let blocks = vec![element(SIMPLE_BLOCK, &[0x82, 0, 0, 0, 0]); n];
    parts.push(element(CLUSTER, &blocks.concat()));
    parts
}

fn steps(seed: usize, n: usize) -> u64 {
    let parts = matroska_reader_family(seed, n);
    STEPS.with(|steps| steps.set(0));
    let mut demuxer = open(&parts);
    assert_eq!(demuxer.info.metadata.len(), 2 * n);
    while demuxer.next_packet().unwrap().is_some() {}
    STEPS.with(|steps| steps.get())
}

#[test]
fn reader_steps_are_linear_in_the_count() {
    for seed in 0..3 {
        let small = steps(seed, 100);
        let large = steps(seed, 800);
        assert!(small > 0);
        assert!(large <= 8 * small + 64, "seed {seed}: {small} -> {large}");
    }
}

#[test]
fn hundreds_of_thousands_of_repeats_read_within_the_time_bound() {
    let (done, finished) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut parts = matroska_reader_family(0, 200_000);
        parts.insert(0, titles(&vec!["t"; 800_000]));
        let mut demuxer = open(&parts);
        while demuxer.next_packet().unwrap().is_some() {}
        done.send(()).unwrap();
    });
    finished
        .recv_timeout(std::time::Duration::from_secs(30))
        .unwrap();
}

#[test]
fn titles_and_tags_are_charged_to_the_memory_budget() {
    let limits = VideoLimits {
        memory_bytes: Some(1 << 20),
        ..VideoLimits::default()
    };
    let count = 40_000;
    for part in [titles(&vec![""; count]), tags(&vec![("n", ""); count])] {
        let opened = try_open(&[part, element(TRACKS, &track(1, 0x11))], &limits);
        assert!(matches!(
            opened.err(),
            Some(CodecError::Limit(StructureLimit::Memory { .. }))
        ));
    }
}

#[test]
fn metadata_reads_as_before() {
    assert_eq!(
        metadata(&[
            titles(&["a", "b"]),
            tags(&[("TITLE", "x"), ("ARTIST", "y"), ("artist", "z")]),
            titles(&["c"]),
            tags(&[("GENRE", "g"), ("Artist", "w")]),
        ]),
        pairs(&[
            ("title", "c"),
            ("title", "b"),
            ("title", "a"),
            ("artist", "y"),
            ("genre", "g"),
        ])
    );
    assert_eq!(
        metadata(&[tags(&[("TITLE", "x"), ("title", "y")]), titles(&["a"])]),
        pairs(&[("title", "a"), ("title", "x")])
    );
    assert_eq!(
        metadata(&[titles(&[]), tags(&[("TITLE", "x")])]),
        pairs(&[("title", "x")])
    );
}

#[test]
fn packets_reach_the_same_stream_as_before() {
    let entries = [track(7, 0x11), track(1, 0x11), track(1, 0x11)];
    let mut demuxer = open(&[
        element(TRACKS, &entries.concat()),
        element(CLUSTER, &element(SIMPLE_BLOCK, &[0x81, 0, 0, 0, 9])),
    ]);
    let packet = demuxer.next_packet().unwrap().unwrap();
    assert_eq!((packet.stream, packet.data), (1, vec![9]));
    assert!(demuxer.next_packet().unwrap().is_none());
}

fn chapters(count: usize) -> Vec<u8> {
    let atoms = element(CHAPTER_ATOM, &element(CHAPTER_TIME_START, &[1])).repeat(count);
    element(CHAPTERS, &element(EDITION_ENTRY, &atoms))
}

fn dolby_vision(bytes: usize) -> Vec<u8> {
    let mapping = [
        element(BLOCK_ADD_ID_TYPE, b"dvcC"),
        element(BLOCK_ADD_ID_EXTRA_DATA, &vec![0; bytes]),
    ];
    let entry = [
        element(TRACK_NUMBER, &[1]),
        element(TRACK_TYPE, &[1]),
        element(BLOCK_ADDITION_MAPPING, &mapping.concat()),
    ];
    element(TRACKS, &element(TRACK_ENTRY, &entry.concat()))
}

#[test]
fn header_fields_are_charged_for_every_copy() {
    let held = |part: Vec<u8>| open(&[part, element(TRACKS, &track(9, 0x11))]).held;
    let field = std::mem::size_of::<(String, String)>();
    type Part<'a> = &'a dyn Fn(usize) -> Vec<u8>;
    let kinds: [(Part<'_>, usize); 6] = [
        (
            &|n| element(SEEK_HEAD, &element(SEEK, &[]).repeat(n)),
            std::mem::size_of::<(u32, u64)>(),
        ),
        (&|n| titles(&vec!["t"; n]), field),
        (&|n| tags(&vec![("n", "v"); n]), field),
        (&chapters, std::mem::size_of::<Chapter>()),
        (
            &|n| element(ATTACHMENTS, &element(ATTACHED_FILE, &[]).repeat(n)),
            std::mem::size_of::<StreamInfo>(),
        ),
        (&|n| dolby_vision(n * 100), 100),
    ];
    for (part, item) in kinds {
        let (none, small, large) = (held(part(0)), held(part(20)), held(part(160)));
        assert!(small - none >= 20 * item * HELD_COPIES);
        assert_eq!(large - none, 8 * (small - none));
    }
}
