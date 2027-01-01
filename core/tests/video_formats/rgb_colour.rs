use std::path::Path;

use iqleb_core::video::{ColorRange, Container, StreamInfo, VideoLimits};

use super::support::{fixture, read_all, remux, Remuxed};
use super::unstated_range::{copied, replaced};

const RGB: &str = "mkv-vp9-rgb.mkv";

fn video_stream(path: &Path) -> StreamInfo {
    let (info, _) = read_all(path, &VideoLimits::default()).unwrap();
    info.streams[0].clone()
}

fn remux_patched(name: &str, target: Container, element: [u8; 4], replacement: [u8; 4]) -> Remuxed {
    let bytes = std::fs::read(fixture(name)).unwrap();
    copied(&replaced(bytes, element, replacement), target)
}

fn matrix_and_range(stream: &StreamInfo) -> (u8, ColorRange) {
    let video = stream.video().unwrap();
    (video.matrix, video.color_range)
}

#[test]
fn every_container_keeps_the_mark_of_rgb_video() {
    assert_eq!(
        matrix_and_range(&video_stream(&fixture(RGB))),
        (0, ColorRange::Full)
    );
    for target in [
        Container::Mkv,
        Container::WebM,
        Container::Mp4,
        Container::M4v,
    ] {
        let copy = remux(&fixture(RGB), target);
        copy.result.unwrap();
        assert_eq!(
            matrix_and_range(&video_stream(&copy.output)),
            (0, ColorRange::Full),
            "{target:?}"
        );
    }
}

#[test]
fn the_vp9_configuration_of_rgb_video_names_rgb() {
    let copy = remux(&fixture(RGB), Container::Mp4);
    copy.result.unwrap();
    let configuration = video_stream(&copy.output).config.codec_private;

    assert_eq!(configuration[7..10], [2, 2, 0]);
}

#[test]
fn rgb_video_without_a_range_keeps_its_mark_in_mp4() {
    let copy = remux_patched(
        RGB,
        Container::Mp4,
        [0x55, 0xB9, 0x81, 2],
        [0x55, 0xB9, 0x81, 0],
    );

    assert_eq!(matrix_and_range(&video_stream(&copy.output)).0, 0);
}

#[test]
fn an_empty_matrix_element_means_unspecified() {
    let copy = remux_patched(
        RGB,
        Container::Mp4,
        [0x55, 0xB1, 0x81, 0],
        [0x55, 0xB1, 0x40, 0],
    );

    assert_eq!(matrix_and_range(&video_stream(&copy.output)).0, 2);
}

#[test]
fn the_vp9_configuration_names_rgb_only_for_full_chroma() {
    let copy = remux_patched(
        "mkv-vp9-opus-chapters.mkv",
        Container::Mp4,
        [0x55, 0xB1, 0x81, 1],
        [0x55, 0xB1, 0x81, 0],
    );

    assert_eq!(video_stream(&copy.output).config.codec_private[9], 2);
}

#[test]
fn a_reserved_zero_for_primaries_is_not_written_to_matroska() {
    let copy = remux_patched(
        "mkv-vp9-opus-chapters.mkv",
        Container::Mkv,
        [0x55, 0xBB, 0x81, 1],
        [0x55, 0xBB, 0x81, 0],
    );

    assert_eq!(video_stream(&copy.output).video().unwrap().primaries, 2);
}
