use iqleb_core::video::{ColorRange, Container, VideoLimits, VideoParams};

use super::support::{fixture, read_all, remux};

const FULL_RANGE: u8 = 1;

struct Vp9Mp4 {
    _dir: tempfile::TempDir,
    path: std::path::PathBuf,
}

fn vp9_mp4(change: impl FnOnce(&mut Vec<u8>, usize)) -> Vp9Mp4 {
    let mut bytes = std::fs::read(fixture("mp4-vp9-opus.mp4")).unwrap();
    let at = bytes.windows(4).position(|four| four == b"vpcC").unwrap() + 4;
    change(&mut bytes, at);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("in.mp4");
    std::fs::write(&path, bytes).unwrap();
    Vp9Mp4 { _dir: dir, path }
}

fn with_colour(range: u8, codes: [u8; 3]) -> Vp9Mp4 {
    vp9_mp4(|bytes, at| {
        bytes[at + 6] |= range;
        bytes[at + 7..at + 10].copy_from_slice(&codes);
    })
}

fn video(path: &std::path::Path) -> VideoParams {
    let (info, _) = read_all(path, &VideoLimits::default()).unwrap();
    info.streams[0].video().unwrap().clone()
}

fn colour(video: &VideoParams) -> ((u8, u8, u8), ColorRange) {
    (
        (video.primaries, video.transfer, video.matrix),
        video.color_range,
    )
}

#[test]
fn colour_named_only_in_the_vp9_configuration_reaches_every_container() {
    for (range, expected) in [(0, ColorRange::Limited), (FULL_RANGE, ColorRange::Full)] {
        let source = with_colour(range, [9, 16, 9]);
        assert_eq!(colour(&video(&source.path)), ((9, 16, 9), expected));
        assert!(video(&source.path).hdr.pq);
        for target in [Container::Mkv, Container::WebM, Container::Mp4] {
            let remuxed = remux(&source.path, target);
            remuxed.result.unwrap();
            assert_eq!(
                colour(&video(&remuxed.output)),
                ((9, 16, 9), expected),
                "{target:?}"
            );
        }
    }
}

#[test]
fn a_vp9_configuration_without_colour_codes_names_no_limited_range() {
    let plain = with_colour(0, [2, 2, 2]);
    assert_eq!(
        colour(&video(&plain.path)),
        ((2, 2, 2), ColorRange::Unspecified)
    );
    let full = with_colour(FULL_RANGE, [2, 2, 2]);
    assert_eq!(colour(&video(&full.path)), ((2, 2, 2), ColorRange::Full));
}

#[test]
fn the_configuration_names_the_colour_of_vp8_too() {
    let source = vp9_mp4(|bytes, at| {
        let entry = bytes[..at]
            .windows(4)
            .rposition(|four| four == b"vp09")
            .unwrap();
        bytes[entry..entry + 4].copy_from_slice(b"vp08");
        bytes[at + 7..at + 10].copy_from_slice(&[9, 16, 9]);
    });
    assert_eq!(
        colour(&video(&source.path)),
        ((9, 16, 9), ColorRange::Limited)
    );
}

#[test]
fn a_colr_box_wins_over_the_vp9_configuration() {
    let source = with_colour(0, [1, 1, 1]);
    let written = remux(&source.path, Container::Mp4);
    written.result.unwrap();
    let mut bytes = std::fs::read(&written.output).unwrap();
    let at = bytes.windows(4).position(|four| four == b"vpcC").unwrap() + 4;
    bytes[at + 6] |= FULL_RANGE;
    bytes[at + 7..at + 10].copy_from_slice(&[9, 16, 9]);
    assert!(bytes.windows(8).any(|eight| eight == b"colrnclx"));
    std::fs::write(&written.output, bytes).unwrap();
    assert_eq!(
        colour(&video(&written.output)),
        ((1, 1, 1), ColorRange::Limited)
    );
}

#[test]
fn a_vp9_configuration_of_another_version_names_no_colour() {
    let source = vp9_mp4(|bytes, at| {
        bytes[at] = 0;
        bytes[at + 7..at + 10].copy_from_slice(&[9, 16, 9]);
    });
    assert_eq!(
        colour(&video(&source.path)),
        ((2, 2, 2), ColorRange::Unspecified)
    );
}
