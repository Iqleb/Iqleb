use std::io::Cursor;

use iqleb_core::audio::{
    encoder, open_m4a, AudioOptions, AudioTags, ChannelLayout, CoverArt, NumberOf, PcmChunk,
    PcmDecoder, PcmEncoder, PcmSpec, SampleFormat,
};
use iqleb_core::OutputFormat;

use crate::audio_formats::support::{info_chunk, parse_wav, run, signal, wav, wav_with, Depth};

fn boxes(bytes: &[u8]) -> Vec<[u8; 4]> {
    let mut found = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        let size = u32::from_be_bytes(bytes[at..at + 4].try_into().unwrap()) as usize;
        found.push(bytes[at + 4..at + 8].try_into().unwrap());
        at += if size == 1 {
            u64::from_be_bytes(bytes[at + 8..at + 16].try_into().unwrap()) as usize
        } else {
            size
        };
    }
    found
}

#[test]
fn wav_converts_to_m4a_and_back_bit_exact_at_every_depth_and_layout() {
    let dir = tempfile::tempdir().unwrap();
    for depth in [Depth::S16, Depth::S24, Depth::S32] {
        for channels in [1_u16, 2, 3, 5, 6, 7] {
            let data = signal(depth, usize::from(channels), 10_000);
            let source = dir.path().join("a.wav");
            let m4a = dir.path().join("b.m4a");
            let back = dir.path().join("c.wav");
            std::fs::write(&source, wav(44_100, channels, depth, &data)).unwrap();
            run(&source, &m4a, OutputFormat::M4a).unwrap();
            let report = run(&m4a, &back, OutputFormat::Wav).unwrap();
            assert!(report.notes.is_empty(), "{depth:?} {channels}");
            let parts = parse_wav(&std::fs::read(&back).unwrap());
            assert_eq!(parts.data, data, "{depth:?} {channels}");
            assert_eq!((parts.rate, parts.channels), (44_100, channels));
        }
    }
}

#[test]
fn flac_converts_to_m4a_and_back_bit_exact() {
    let dir = tempfile::tempdir().unwrap();
    let data = signal(Depth::S24, 2, 12_345);
    let (source, flac, m4a, back) = (
        dir.path().join("a.wav"),
        dir.path().join("b.flac"),
        dir.path().join("c.m4a"),
        dir.path().join("d.wav"),
    );
    std::fs::write(&source, wav(96_000, 2, Depth::S24, &data)).unwrap();
    run(&source, &flac, OutputFormat::Flac).unwrap();
    run(&flac, &m4a, OutputFormat::M4a).unwrap();
    run(&m4a, &back, OutputFormat::Wav).unwrap();
    assert_eq!(parse_wav(&std::fs::read(&back).unwrap()).data, data);
}

#[test]
fn the_file_puts_moov_before_mdat_and_reports_its_exact_length() {
    let dir = tempfile::tempdir().unwrap();
    let (source, m4a) = (dir.path().join("a.wav"), dir.path().join("b.m4a"));
    std::fs::write(
        &source,
        wav(48_000, 2, Depth::S16, &signal(Depth::S16, 2, 9_001)),
    )
    .unwrap();
    run(&source, &m4a, OutputFormat::M4a).unwrap();
    let bytes = std::fs::read(&m4a).unwrap();
    assert_eq!(boxes(&bytes), [*b"ftyp", *b"moov", *b"mdat"]);
    assert_eq!(&bytes[4..12], b"ftypM4A ");
    let decoder = open_m4a(&m4a).unwrap();
    assert_eq!(decoder.info().total_frames, Some(9_001));
    assert_eq!(decoder.info().spec.sample_rate, 48_000);
}

#[test]
fn an_8_bit_source_is_stored_as_16_bit_with_the_same_samples() {
    let dir = tempfile::tempdir().unwrap();
    let (source, m4a, back) = (
        dir.path().join("a.wav"),
        dir.path().join("b.m4a"),
        dir.path().join("c.wav"),
    );
    let data = signal(Depth::U8, 1, 5_000);
    std::fs::write(&source, wav(8_000, 1, Depth::U8, &data)).unwrap();
    run(&source, &m4a, OutputFormat::M4a).unwrap();
    run(&m4a, &back, OutputFormat::Wav).unwrap();
    let parts = parse_wav(&std::fs::read(&back).unwrap());
    assert_eq!(parts.bits, 16);
    let expected: Vec<u8> = data
        .iter()
        .flat_map(|byte| ((i16::from(*byte) - 128) << 8).to_le_bytes())
        .collect();
    assert_eq!(parts.data, expected);
}

#[test]
fn tags_are_written_to_ilst_and_read_back() {
    let dir = tempfile::tempdir().unwrap();
    let (source, m4a) = (dir.path().join("a.wav"), dir.path().join("b.m4a"));
    std::fs::write(
        &source,
        wav_with(
            44_100,
            2,
            Depth::S16,
            &[info_chunk(&[
                (b"INAM", "Blue"),
                (b"IART", "Someone"),
                (b"IPRD", "The Album"),
                (b"ITRK", "3/12"),
                (b"ICRD", "1999-05-01"),
                (b"IGNR", "Jazz"),
                (b"ICMT", "a note"),
            ])],
            &signal(Depth::S16, 2, 2_000),
        ),
    )
    .unwrap();
    let report = run(&source, &m4a, OutputFormat::M4a).unwrap();
    assert!(report.notes.is_empty(), "{:?}", report.notes);
    let decoder = open_m4a(&m4a).unwrap();
    let tags = decoder.tags();
    assert_eq!(tags.title.as_deref(), Some("Blue"));
    assert_eq!(tags.artist.as_deref(), Some("Someone"));
    assert_eq!(tags.album.as_deref(), Some("The Album"));
    assert_eq!(tags.genre.as_deref(), Some("Jazz"));
    assert_eq!(tags.comment.as_deref(), Some("a note"));
    assert_eq!(tags.year, Some(1999));
    assert_eq!(
        tags.track,
        Some(NumberOf {
            number: 3,
            total: Some(12)
        })
    );
}

fn encode_direct(spec: PcmSpec, tags: &AudioTags, data: Vec<u8>) -> Vec<u8> {
    let mut encoder = encoder(OutputFormat::M4a, &AudioOptions::default()).unwrap();
    let mut sink = Cursor::new(Vec::new());
    encoder.begin(&mut sink, &spec, None, tags).unwrap();
    encoder
        .write(&mut sink, &PcmChunk::new(spec, data).unwrap())
        .unwrap();
    encoder.finish(&mut sink).unwrap();
    sink.into_inner()
}

#[test]
fn cover_art_and_disc_numbers_survive_in_the_file() {
    let dir = tempfile::tempdir().unwrap();
    let spec = PcmSpec {
        sample_rate: 44_100,
        layout: ChannelLayout::STEREO,
        format: SampleFormat::S16,
    };
    let tags = AudioTags {
        title: Some("Cover".into()),
        disc: Some(NumberOf {
            number: 2,
            total: Some(3),
        }),
        album_artist: Some("Band".into()),
        cover: Some(CoverArt {
            mime: "image/png".into(),
            data: b"\x89PNG\r\n\x1a\nfake".to_vec(),
        }),
        ..AudioTags::default()
    };
    let bytes = encode_direct(spec, &tags, vec![1; 4 * 6_000]);
    let path = dir.path().join("cover.m4a");
    std::fs::write(&path, bytes).unwrap();
    let decoder = open_m4a(&path).unwrap();
    assert_eq!(decoder.tags(), &tags);
}

#[test]
fn a_file_larger_than_one_copy_block_keeps_every_sample() {
    let dir = tempfile::tempdir().unwrap();
    let frames = 300_000;
    let data = signal(Depth::S32, 2, frames);
    let (source, m4a, back) = (
        dir.path().join("a.wav"),
        dir.path().join("b.m4a"),
        dir.path().join("c.wav"),
    );
    std::fs::write(&source, wav(44_100, 2, Depth::S32, &data)).unwrap();
    run(&source, &m4a, OutputFormat::M4a).unwrap();
    assert!(std::fs::metadata(&m4a).unwrap().len() > 1 << 20);
    run(&m4a, &back, OutputFormat::Wav).unwrap();
    assert_eq!(parse_wav(&std::fs::read(&back).unwrap()).data, data);
}
