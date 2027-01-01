use iqleb_core::video::{
    convert_video, muxer_for, open_demuxer, Container, UnknownDiskSpace, VideoLimits, VideoOptions,
    VideoRequest,
};
use iqleb_core::{ConversionCancellation, OnExisting};

use super::support::*;
use super::ts_edit::Ts;

fn remux_limited(name: &str, limits: VideoLimits) -> Remuxed {
    remux_with(
        &fixture(name),
        Container::Mkv,
        &limits,
        &VideoOptions::default(),
        &ConversionCancellation::new(),
    )
}

#[test]
fn more_streams_than_the_limit_are_refused_before_any_packet_is_read() {
    let limits = VideoLimits {
        max_streams: 2,
        ..VideoLimits::default()
    };
    let remuxed = remux_limited("ts-satellite-mpeg2-ac3-mp2.ts", limits);
    assert_eq!(refusal_kind(&remuxed.result), "video-stream-limit");
    assert!(!remuxed.output.exists());
    let limits = VideoLimits {
        max_streams: 3,
        ..VideoLimits::default()
    };
    assert!(remux_limited("ts-satellite-mpeg2-ac3-mp2.ts", limits)
        .result
        .is_ok());
}

#[test]
fn a_duration_above_the_limit_is_refused_from_the_declared_length() {
    let limits = VideoLimits {
        max_duration_seconds: 1,
        ..VideoLimits::default()
    };
    for name in ["ts-h264-aac-adts.ts", "vob-mpeg2-ac3.vob"] {
        let remuxed = remux_limited(name, limits);
        assert_eq!(
            refusal_kind(&remuxed.result),
            "video-duration-limit",
            "{name}"
        );
    }
}

#[test]
fn a_packet_count_above_the_limit_is_refused_while_reading() {
    let limits = VideoLimits {
        max_packets: 10,
        ..VideoLimits::default()
    };
    let remuxed = remux_limited("ts-h264-aac-adts.ts", limits);
    assert_eq!(refusal_kind(&remuxed.result), "video-packet-limit");
}

#[test]
fn a_resolution_above_the_limit_is_refused() {
    let limits = VideoLimits {
        max_width: 32,
        ..VideoLimits::default()
    };
    let remuxed = remux_limited("ts-mpeg2-mp2.ts", limits);
    assert_eq!(refusal_kind(&remuxed.result), "video-resolution-limit");
}

#[test]
fn a_pes_packet_that_never_ends_is_refused_at_the_packet_size_limit() {
    let mut ts = Ts::parse(&std::fs::read(fixture("ts-mpeg2-mp2.ts")).unwrap());
    let video = ts.video_pid();
    ts.push_pes(video, 0xE0, Some(0), &vec![0x55; 3 << 20]);
    let limits = VideoLimits {
        max_packet_bytes: 1 << 20,
        ..VideoLimits::default()
    };
    let result = read_bytes_with(&ts.bytes(), "bomb.ts", &limits);
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("bomb.ts");
    std::fs::write(&input, ts.bytes()).unwrap();
    let remuxed = remux_with(
        &input,
        Container::Mkv,
        &limits,
        &VideoOptions::default(),
        &ConversionCancellation::new(),
    );
    assert_eq!(refusal_kind(&remuxed.result), "video-packet-size-limit");
    assert!(result.is_err());
}

#[test]
fn a_video_with_no_readable_picture_inside_the_probe_window_is_refused() {
    let limits = VideoLimits {
        max_probe_bytes: 1500,
        ..VideoLimits::default()
    };
    let error = match read_bytes_with(
        &std::fs::read(fixture("ts-h264-aac-adts.ts")).unwrap(),
        "probe.ts",
        &limits,
    ) {
        Ok(_) => panic!("opened"),
        Err(error) => error.to_string(),
    };
    assert!(error.contains("no readable video picture"), "{error}");
}

#[test]
fn a_program_with_many_streams_lists_them_and_reads_the_two_it_copies() {
    let mut ts = Ts::parse(&std::fs::read(fixture("ts-mpeg2-mp2.ts")).unwrap());
    let extra: Vec<(u8, u16, Vec<u8>)> = (0..20)
        .map(|index| (0x06, 0x400 + index, vec![0x59, 0x00]))
        .collect();
    ts.add_streams(&extra);
    let read = read_bytes(&ts.bytes(), "many.ts").unwrap();
    assert_eq!(read.info.streams.len(), 22);
    assert_eq!(read.damage.total(), 0);
}

#[test]
fn cancelling_stops_the_read_and_publishes_nothing() {
    let input = fixture("ts-h264-aac-adts.ts");
    let limits = VideoLimits::default();
    let dir = tempfile::tempdir().unwrap();
    let output = dir.path().join("out.mkv");
    let cancellation = ConversionCancellation::new();
    let mut demuxer = open_demuxer(&input, &limits).unwrap();
    let mut muxer = muxer_for(Container::Mkv).unwrap();
    let request = VideoRequest {
        input: &input,
        output: &output,
        options: &VideoOptions::default(),
        limits: &limits,
        on_existing: OnExisting::Replace,
        cancellation: &cancellation,
        disk: &UnknownDiskSpace,
    };
    let error = convert_video(&request, &mut demuxer, &mut muxer, |progress| {
        if progress.presented_micros > 0 {
            cancellation.cancel();
        }
    })
    .unwrap_err();
    assert_eq!(error.kind(), "cancelled");
    assert!(!output.exists());
}
