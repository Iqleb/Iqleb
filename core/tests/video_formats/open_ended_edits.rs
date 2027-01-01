use std::path::{Path, PathBuf};

use iqleb_core::video::{
    open_demuxer, preview, Codec, Container, Demuxer, PlanDescription, StreamInfo,
    UnknownDiskSpace, VideoLimits, VideoOptions, VideoPreview,
};
use iqleb_core::{convert, ConvertOptions, IqlebError, OutputFormat};

use super::support::*;

const FRAGMENTED: &str = "mp4-fragmented.mp4";
const MEDIA_TIME: i64 = 1024;

pub(super) fn boxed(kind: &[u8; 4], body: &[u8]) -> Vec<u8> {
    let mut out = (body.len() as u32 + 8).to_be_bytes().to_vec();
    out.extend_from_slice(kind);
    out.extend_from_slice(body);
    out
}

fn edits(segments: &[(u32, i32)]) -> Vec<u8> {
    let mut body = vec![0; 4];
    body.extend_from_slice(&(segments.len() as u32).to_be_bytes());
    for (duration, media_time) in segments {
        body.extend_from_slice(&duration.to_be_bytes());
        body.extend_from_slice(&media_time.to_be_bytes());
        body.extend_from_slice(&[0, 1, 0, 0]);
    }
    boxed(b"edts", &boxed(b"elst", &body))
}

fn with_track_edits(data: &[u8], next: &mut dyn FnMut() -> Option<Vec<u8>>) -> Vec<u8> {
    let mut out = Vec::new();
    let mut rest = data;
    while !rest.is_empty() {
        let size = u32::from_be_bytes(rest[..4].try_into().unwrap()) as usize;
        let kind: [u8; 4] = rest[4..8].try_into().unwrap();
        let body = &rest[8..size];
        match (&kind, (&kind == b"trak").then(&mut *next).flatten()) {
            (b"moov", _) => out.extend(boxed(&kind, &with_track_edits(body, next))),
            (b"trak", Some(edits)) => {
                let others = with_track_edits(body, next);
                out.extend(boxed(&kind, &[edits, others].concat()));
            }
            (b"edts", _) => {}
            _ => out.extend_from_slice(&rest[..size]),
        }
        rest = &rest[size..];
    }
    out
}

fn with_edits(data: &[u8], segments: &[(u32, i32)]) -> Vec<u8> {
    with_track_edits(data, &mut || Some(edits(segments)))
}

fn source(segments: &[(u32, i32)]) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("in.mp4");
    let data = std::fs::read(fixture(FRAGMENTED)).unwrap();
    std::fs::write(&path, with_edits(&data, segments)).unwrap();
    (dir, path)
}

fn shown(stream: &StreamInfo) -> (i64, i64) {
    let segment = stream
        .edit_list
        .iter()
        .find(|segment| segment.media_time >= 0)
        .unwrap();
    let begin = segment.media_time;
    (begin, begin + segment.duration as i64)
}

#[test]
fn an_edit_of_open_length_shows_the_rest_of_every_stream() {
    let (_dir, input) = source(&[(0, MEDIA_TIME as i32)]);
    let limits = VideoLimits::default();
    let (_, wanted) = read_all(&input, &limits).unwrap();
    for target in [
        Container::Mp4,
        Container::Mov,
        Container::ThreeGp,
        Container::ThreeG2,
        Container::M4v,
    ] {
        let remuxed = remux(&input, target);
        remuxed.result.unwrap();
        let (info, packets) = read_all(&remuxed.output, &limits).unwrap();
        assert_eq!(packets.len(), wanted.len());
        for (index, stream) in info.streams.iter().enumerate() {
            let last = packets
                .iter()
                .filter(|packet| packet.stream == index)
                .map(|packet| packet.pts.unwrap() + packet.duration as i64)
                .max()
                .unwrap();
            let millisecond = i64::from(stream.timebase.den) / 1000 + 1;
            let (begin, end) = shown(stream);
            assert_eq!(begin, MEDIA_TIME, "{target:?}");
            assert!(
                (end - last).abs() <= millisecond,
                "{target:?}: {end} {last}"
            );
        }
    }
}

fn with_later_fragments(mut data: Vec<u8>, ticks: u64) -> Vec<u8> {
    let places: Vec<usize> = (0..data.len() - 4)
        .filter(|at| &data[*at..at + 4] == b"tfdt")
        .collect();
    assert!(!places.is_empty());
    for at in places {
        assert_eq!(data[at + 4], 1);
        let field = at + 8..at + 16;
        let time = u64::from_be_bytes(data[field.clone()].try_into().unwrap());
        data[field].copy_from_slice(&(time + ticks).to_be_bytes());
    }
    data
}

#[test]
fn an_open_edit_that_starts_before_the_first_fragment_shows_every_stream() {
    let (_dir, input) = source(&[(0, MEDIA_TIME as i32)]);
    let later = with_later_fragments(std::fs::read(&input).unwrap(), 96_000);
    std::fs::write(&input, later).unwrap();
    let remuxed = remux(&input, Container::Mov);
    remuxed.result.unwrap();
    let (info, _) = read_all(&remuxed.output, &VideoLimits::default()).unwrap();
    for stream in &info.streams {
        let (begin, end) = shown(stream);
        assert_eq!(begin, 0);
        assert!(stream.timebase.to_micros(end) >= 900_000);
    }
}

#[test]
fn an_open_edit_keeps_the_sound_copied_into_m4a() {
    let (dir, input) = source(&[(0, MEDIA_TIME as i32)]);
    let output = dir.path().join("out.m4a");
    let options = ConvertOptions {
        to: OutputFormat::M4a,
        ..Default::default()
    };
    convert(&input, &output, &options, |_| {}).unwrap();
    let (info, _) = read_all(&output, &VideoLimits::default()).unwrap();
    let (begin, end) = shown(&info.streams[0]);
    assert_eq!(begin, MEDIA_TIME);
    assert!(info.streams[0].timebase.to_micros(end - begin) >= 900_000);
}

#[test]
fn an_edit_with_a_length_keeps_it() {
    let (_dir, input) = source(&[(300, MEDIA_TIME as i32)]);
    let remuxed = remux(&input, Container::Mov);
    remuxed.result.unwrap();
    let (info, _) = read_all(&remuxed.output, &VideoLimits::default()).unwrap();
    for stream in &info.streams {
        let (begin, end) = shown(stream);
        assert_eq!(stream.timebase.to_micros(end - begin), 300_000);
    }
}

#[test]
fn a_late_start_before_an_open_edit_is_kept() {
    let (_dir, input) = source(&[(200, -1), (0, 0)]);
    let remuxed = remux(&input, Container::Mov);
    remuxed.result.unwrap();
    let (info, _) = read_all(&remuxed.output, &VideoLimits::default()).unwrap();
    for stream in &info.streams {
        assert_eq!(stream.edit_list[0].media_time, -1);
        let empty = stream.edit_list[0].duration as i64;
        assert_eq!(stream.timebase.to_micros(empty), 200_000);
        assert!(stream.edit_list[1].duration > 0);
    }
}

const TWO_SEGMENTS: &[(u32, i32)] = &[(200, 0), (200, 24_000)];

fn previewed(input: &Path, output: &Path, target: Container) -> Result<VideoPreview, IqlebError> {
    let options = VideoOptions::default();
    preview(input, output, target, &options, &UnknownDiskSpace)
}

#[test]
fn a_preview_refuses_an_edit_list_that_matroska_cannot_hold() {
    let (dir, input) = source(TWO_SEGMENTS);
    let output = dir.path().join("out.mkv");
    let options = ConvertOptions {
        to: OutputFormat::Mkv,
        ..Default::default()
    };
    let failed = convert(&input, &output, &options, |_| {}).unwrap_err();
    let refused = previewed(&input, &output, Container::Mkv).unwrap_err();
    assert!(
        refused.to_string().contains("edit list of 2 segments"),
        "{refused}"
    );
    assert_eq!(refused.to_string(), failed.to_string());
    assert_eq!(refused.kind(), failed.kind());
}

#[test]
fn a_preview_to_webm_refuses_the_same_edit_list() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("in.mp4");
    let data = std::fs::read(fixture("mp4-vp9-opus.mp4")).unwrap();
    let edited = with_edits(&data, TWO_SEGMENTS);
    std::fs::write(&input, edited).unwrap();
    let refused = previewed(&input, &dir.path().join("out.webm"), Container::WebM).unwrap_err();
    assert!(
        refused.to_string().contains("edit list of 2 segments"),
        "{refused}"
    );
}

#[test]
fn a_preview_accepts_the_edit_lists_that_the_target_holds() {
    for (segments, target) in [
        (&[(300, MEDIA_TIME as i32)][..], Container::Mkv),
        (TWO_SEGMENTS, Container::Mov),
    ] {
        let (dir, input) = source(segments);
        let shown = previewed(&input, &dir.path().join("out"), target).unwrap();
        assert!(
            matches!(shown.description, PlanDescription::Remux { .. }),
            "{shown:?}"
        );
    }
}

#[test]
fn a_preview_ignores_the_edit_list_of_a_stream_that_is_left_out() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("in.mp4");
    let data = std::fs::read(fixture("mp4-h264-aac-timed-text.mp4")).unwrap();
    let mut track = 0;
    let edited = with_track_edits(&data, &mut || {
        track += 1;
        (track == 3).then(|| edits(TWO_SEGMENTS))
    });
    std::fs::write(&input, edited).unwrap();
    let limits = VideoLimits::default();
    let info = open_demuxer(&input, &limits).unwrap().info().clone();
    assert_eq!(info.streams[2].codec, Codec::TimedText);
    assert_eq!(info.streams[2].edit_list.len(), 2);
    let shown = previewed(&input, &dir.path().join("out.mkv"), Container::Mkv).unwrap();
    assert!(
        matches!(shown.description, PlanDescription::Remux { .. }),
        "{shown:?}"
    );
}
