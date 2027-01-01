use std::path::Path;

use iqleb_core::video::{ColorRange, Container, VideoLimits};

use super::support::{fixture, read_all, remux, Remuxed};

const RANGE_LIMITED: [u8; 4] = [0x55, 0xB9, 0x81, 1];
const VOID: [u8; 4] = [0xEC, 0x82, 0, 0];
const CODECS: [&str; 3] = ["h264", "hevc", "vp9"];

fn full_range_stream(codec: &str) -> Vec<u8> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/unstated-range")
        .join(format!("full-{codec}.mkv"));
    std::fs::read(path).unwrap()
}

pub(super) fn replaced(mut bytes: Vec<u8>, element: [u8; 4], replacement: [u8; 4]) -> Vec<u8> {
    let at = bytes.windows(4).position(|found| found == element).unwrap();
    bytes[at..at + 4].copy_from_slice(&replacement);
    bytes
}

pub(super) fn copied(bytes: &[u8], target: Container) -> Remuxed {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("in.mkv");
    std::fs::write(&input, bytes).unwrap();
    let copy = remux(&input, target);
    assert!(copy.result.is_ok(), "{:?}", copy.result);
    copy
}

fn colour(path: &Path) -> ([u8; 3], ColorRange) {
    let (info, _) = read_all(path, &VideoLimits::default()).unwrap();
    let video = info.streams[0].video().unwrap();
    (
        [video.primaries, video.transfer, video.matrix],
        video.color_range,
    )
}

fn after(bytes: &[u8], label: &[u8; 4]) -> Option<usize> {
    bytes
        .windows(4)
        .position(|found| found == label)
        .map(|at| at + 4)
}

#[test]
fn mp4_takes_a_range_that_the_source_does_not_state_from_the_stream() {
    for codec in CODECS {
        let copy = copied(&full_range_stream(codec), Container::Mp4);
        assert_eq!(colour(&copy.output), ([1; 3], ColorRange::Full), "{codec}");
    }
}

#[test]
fn both_colour_boxes_of_vp9_name_the_same_range() {
    let source = std::fs::read(fixture("mkv-vp9-opus-chapters.mkv")).unwrap();
    let limited = replaced(source, RANGE_LIMITED, VOID);
    for (stream, full) in [(full_range_stream("vp9"), 1), (limited, 0)] {
        let copy = copied(&stream, Container::Mp4);
        let written = std::fs::read(&copy.output).unwrap();
        let configuration = after(&written, b"vpcC").unwrap();
        let colour = after(&written, b"nclx").unwrap();
        assert_eq!(written[configuration + 6] & 1, full);
        assert_eq!(written[colour + 6] >> 7, full);
    }
}

#[test]
fn a_range_that_the_source_states_wins_over_the_stream() {
    for codec in CODECS {
        let stated = replaced(full_range_stream(codec), VOID, RANGE_LIMITED);
        let copy = copied(&stated, Container::Mp4);
        assert_eq!(
            colour(&copy.output),
            ([1; 3], ColorRange::Limited),
            "{codec}"
        );
    }
}

#[test]
fn mov_states_no_range_and_none_is_read_back() {
    for codec in ["h264", "hevc"] {
        let mov = copied(&full_range_stream(codec), Container::Mov);
        assert_eq!(
            colour(&mov.output),
            ([1; 3], ColorRange::Unspecified),
            "{codec}"
        );
        for (target, range) in [
            (Container::Mkv, ColorRange::Unspecified),
            (Container::Mp4, ColorRange::Full),
        ] {
            let copy = remux(&mov.output, target);
            assert!(copy.result.is_ok(), "{:?}", copy.result);
            assert_eq!(colour(&copy.output), ([1; 3], range), "{codec} {target:?}");
        }
    }
}

#[test]
fn a_vp9_stream_without_colour_codes_gets_no_colour_box() {
    let mut source = full_range_stream("vp9");
    for id in [0xB1, 0xBA, 0xBB] {
        source = replaced(source, [0x55, id, 0x81, 1], VOID);
    }
    let copy = copied(&source, Container::Mp4);
    assert_eq!(after(&std::fs::read(&copy.output).unwrap(), b"colr"), None);
    assert_eq!(colour(&copy.output), ([2; 3], ColorRange::Full));
}

#[test]
fn a_range_named_only_in_the_vp9_configuration_of_the_source_is_used() {
    let copy = copied(&full_range_stream("vp9"), Container::Mp4);
    let written = std::fs::read(&copy.output).unwrap();
    let source = replaced(written, *b"nclx", *b"nclc");
    let again = copied(&source, Container::Mp4);
    assert_eq!(colour(&again.output), ([1; 3], ColorRange::Full));
}
