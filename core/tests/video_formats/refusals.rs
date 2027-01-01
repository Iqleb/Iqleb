use iqleb_core::video::{
    open_demuxer, Container, Demuxer, EditSegment, MatroskaMuxer, Muxer, VideoLimits, VideoOptions,
};
use iqleb_core::ConversionCancellation;

use super::support::*;

const KEEP: &[u8] = b"an existing destination";

fn keep(path: &std::path::Path) {
    std::fs::write(path, KEEP).unwrap();
}

fn leftovers(remuxed: &Remuxed) -> Vec<String> {
    std::fs::read_dir(remuxed.output.parent().unwrap())
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|name| !name.starts_with("out."))
        .collect()
}

#[test]
fn a_codec_the_target_cannot_carry_refuses_before_anything_is_written() {
    let remuxed = remux_prepared(
        &fixture("mp4-h264-aac.mp4"),
        Container::WebM,
        &VideoLimits::default(),
        &VideoOptions::default(),
        &ConversionCancellation::new(),
        keep,
    );
    let error = remuxed.result.as_ref().unwrap_err();
    assert_eq!(error.kind(), "video-codec-not-carried");
    assert!(error.to_string().ends_with(
        "WebM cannot carry H.264 streams, and Iqleb copies packets without re-encoding them. Choose a container that carries H.264."
    ));
    assert_eq!(std::fs::read(&remuxed.output).unwrap(), KEEP);
    assert!(leftovers(&remuxed).is_empty());
}

#[test]
fn a_cancelled_remux_keeps_the_existing_destination() {
    let cancellation = ConversionCancellation::new();
    cancellation.cancel();
    let remuxed = remux_prepared(
        &fixture("mkv-h264-flac.mkv"),
        Container::Mp4,
        &VideoLimits::default(),
        &VideoOptions::default(),
        &cancellation,
        keep,
    );
    assert_eq!(remuxed.result.as_ref().unwrap_err().kind(), "cancelled");
    assert_eq!(std::fs::read(&remuxed.output).unwrap(), KEEP);
    assert!(leftovers(&remuxed).is_empty());
}

#[test]
fn surplus_streams_are_left_out_and_counted() {
    let remuxed = remux(&fixture("mkv-h264-two-aac-subtitle.mkv"), Container::Mp4);
    let report = remuxed.result.unwrap();
    assert_eq!((report.dropped.audio, report.dropped.subtitle), (1, 1));
    assert_eq!(report.notes[0].code(), "video-streams-dropped");
    let (info, _) = read_all(&remuxed.output, &VideoLimits::default()).unwrap();
    assert_eq!(info.streams.len(), 2);
}

#[test]
fn fail_on_loss_refuses_a_remux_that_would_leave_streams_out() {
    let remuxed = remux_prepared(
        &fixture("mkv-h264-two-aac-subtitle.mkv"),
        Container::Mkv,
        &VideoLimits::default(),
        &VideoOptions {
            fail_on_loss: true,
            ..Default::default()
        },
        &ConversionCancellation::new(),
        keep,
    );
    assert_eq!(
        remuxed.result.as_ref().unwrap_err().kind(),
        "video-fidelity-loss"
    );
    assert_eq!(std::fs::read(&remuxed.output).unwrap(), KEEP);
}

#[test]
fn an_edit_list_matroska_cannot_express_is_refused_rather_than_retimed() {
    let demuxer = open_demuxer(&fixture("mp4-h264-aac.mp4"), &VideoLimits::default()).unwrap();
    let mut info = demuxer.info().clone();
    let segment = EditSegment {
        media_time: 0,
        duration: 100,
        rate_num: 1,
        rate_den: 0,
    };
    info.streams[0].edit_list = vec![segment, segment];
    let mut muxer = MatroskaMuxer::new(Container::Mkv);
    let mut sink = std::io::Cursor::new(Vec::new());
    let error = muxer.begin(&mut sink, &info).unwrap_err();
    assert_eq!(
        error.to_string(),
        "the H.264 stream has an edit list of 2 segments, which Matroska cannot express without re-timing packets"
    );
}
