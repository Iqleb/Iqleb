use iqleb_core::video::{open_demuxer, Demuxer, VideoInspection, VideoLimits};
use serde_json::{json, Value};

use super::support::{fixture, remux, FIXTURES, TARGETS};

fn inspect(name: &str) -> VideoInspection {
    let demuxer = open_demuxer(&fixture(name), &VideoLimits::default()).unwrap();
    VideoInspection::from_info(demuxer.info())
}

fn selected(name: &str) -> Vec<bool> {
    let streams = inspect(name).streams;
    streams.iter().map(|stream| stream.selected).collect()
}

#[test]
fn a_stream_that_only_some_containers_copy_is_not_marked_as_left_out() {
    assert_eq!(selected("phone-h263-amr-text.3gp"), [true, true, true]);
    assert_eq!(selected("phone-h263-amr.3gp"), [true, true]);
    assert_eq!(selected("mp4-h264-aac-timed-text.mp4"), [true, true, true]);
}

#[test]
fn a_stream_that_no_container_copies_stays_marked_as_left_out() {
    assert_eq!(
        selected("mkv-h264-two-aac-subtitle.mkv"),
        [true, true, false, false]
    );
}

#[test]
fn as_many_streams_are_unmarked_as_the_best_container_copies() {
    for name in FIXTURES {
        let copied = TARGETS
            .into_iter()
            .filter_map(|target| remux(&fixture(name), target).result.ok())
            .map(|report| report.copied_streams.len())
            .max()
            .unwrap_or(0);
        let unmarked = selected(name).into_iter().filter(|kept| *kept).count();
        assert_eq!(unmarked, copied, "{name}");
    }
}

#[test]
fn a_stream_names_the_offered_targets_that_leave_it_out() {
    let inspection = inspect("mp4-h264-aac-timed-text.mp4");
    let left_out: Vec<_> = inspection
        .streams
        .iter()
        .map(|stream| serde_json::to_value(stream).unwrap()["leftOutBy"].clone())
        .collect();
    assert_eq!(left_out, [Value::Null, Value::Null, json!(["mkv"])]);
}

#[test]
fn a_stream_that_every_target_leaves_out_names_none() {
    let inspection = inspect("mkv-h264-two-aac-subtitle.mkv");
    for stream in &inspection.streams {
        assert_eq!(
            serde_json::to_value(stream).unwrap().get("leftOutBy"),
            None,
            "{stream:?}"
        );
    }
}
