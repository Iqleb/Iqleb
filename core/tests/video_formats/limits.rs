use iqleb_core::video::{
    open_demuxer, CodecError, Container, Demuxer, StructureLimit, VideoLimits, VideoOptions,
};
use iqleb_core::ConversionCancellation;

use super::support::*;

fn limited(edit: impl FnOnce(&mut VideoLimits)) -> VideoLimits {
    let mut limits = VideoLimits::default();
    edit(&mut limits);
    limits
}

fn remux_limited(name: &str, target: Container, limits: &VideoLimits) -> Remuxed {
    open_demuxer(&fixture(name), limits).unwrap();
    remux_with(
        &fixture(name),
        target,
        limits,
        &VideoOptions::default(),
        &ConversionCancellation::new(),
    )
}

fn open_error(name: &str, limits: &VideoLimits) -> CodecError {
    match open_demuxer(&fixture(name), limits) {
        Ok(_) => panic!("{name} opened under {limits:?}"),
        Err(error) => error,
    }
}

#[test]
fn every_reader_stops_at_the_element_limit() {
    for name in ["mp4-h264-aac.mp4", "mkv-h264-flac.mkv"] {
        let error = open_error(name, &limited(|l| l.max_elements = 8));
        assert!(
            matches!(error, CodecError::Limit(StructureLimit::Elements(8))),
            "{name}: {error}"
        );
    }
    let declared = open_demuxer(&fixture("mkv-h264-flac.mkv"), &VideoLimits::default())
        .unwrap()
        .info()
        .elements;
    let remuxed = remux_limited(
        "mkv-h264-flac.mkv",
        Container::Mp4,
        &limited(|l| l.max_elements = declared + 5),
    );
    assert_eq!(remuxed.result.unwrap_err().kind(), "video-element-limit");
    assert!(!remuxed.output.exists());
    let fragments = open_demuxer(&fixture("mp4-fragmented.mp4"), &VideoLimits::default())
        .unwrap()
        .info()
        .elements;
    let remuxed = remux_limited(
        "mp4-fragmented.mp4",
        Container::Mkv,
        &limited(|l| l.max_elements = fragments + 5),
    );
    assert_eq!(remuxed.result.unwrap_err().kind(), "video-element-limit");
}

#[test]
fn every_reader_stops_at_the_nesting_limit() {
    for name in ["mp4-h264-aac.mp4", "mkv-vp9-opus-chapters.mkv"] {
        let error = open_error(name, &limited(|l| l.max_nesting_depth = 2));
        assert!(
            matches!(error, CodecError::Limit(StructureLimit::Depth(2))),
            "{name}: {error}"
        );
    }
}

#[test]
fn a_value_equal_to_the_element_and_depth_limits_still_converts() {
    for name in ["mp4-h264-aac.mp4", "webm-vp8-vorbis.webm"] {
        let mut demuxer = open_demuxer(&fixture(name), &VideoLimits::default()).unwrap();
        while demuxer.next_packet().unwrap().is_some() {}
        let info = demuxer.info();
        let exact = limited(|l| {
            l.max_elements = info.elements;
            l.max_nesting_depth = info.nesting_depth;
        });
        remux_limited(name, Container::Mkv, &exact).result.unwrap();
    }
}

#[test]
fn packet_count_and_size_limits_refuse_declared_and_while_reading() {
    let remuxed = remux_limited(
        "mp4-h264-aac.mp4",
        Container::Mkv,
        &limited(|l| l.max_packets = 5),
    );
    assert_eq!(remuxed.result.unwrap_err().kind(), "video-packet-limit");
    let remuxed = remux_limited(
        "mkv-h264-flac.mkv",
        Container::Mp4,
        &limited(|l| l.max_packets = 5),
    );
    assert_eq!(remuxed.result.unwrap_err().kind(), "video-packet-limit");
    assert!(!remuxed.output.exists());
    for name in ["mp4-h264-aac.mp4", "mkv-h264-flac.mkv"] {
        let remuxed = remux_limited(name, Container::Mkv, &limited(|l| l.max_packet_bytes = 64));
        assert_eq!(
            remuxed.result.unwrap_err().kind(),
            "video-packet-size-limit",
            "{name}"
        );
    }
}

#[test]
fn duration_and_resolution_limits_apply_to_real_containers() {
    let remuxed = remux_limited(
        "mov-hevc-aac-rotated.mov",
        Container::Mp4,
        &limited(|l| l.max_width = 32),
    );
    assert_eq!(remuxed.result.unwrap_err().kind(), "video-resolution-limit");
    let remuxed = remux_limited(
        "webm-vp8-vorbis.webm",
        Container::Mkv,
        &limited(|l| l.max_duration_seconds = 0),
    );
    assert_eq!(remuxed.result.unwrap_err().kind(), "video-duration-limit");
}
