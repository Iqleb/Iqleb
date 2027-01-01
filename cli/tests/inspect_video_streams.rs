use crate::common::{iqleb, stderr_of};
use crate::video_audio_routes::fixture;

fn stream_lines(name: &str) -> Vec<String> {
    let output = iqleb().arg("inspect").arg(fixture(name)).output().unwrap();
    assert!(output.status.success(), "{}", stderr_of(&output));
    let text = String::from_utf8(output.stdout).unwrap();
    let lines = text.lines().filter(|line| line.starts_with("stream "));
    lines.map(str::to_string).collect()
}

#[test]
fn a_text_track_shows_the_targets_that_leave_it_out() {
    let lines = stream_lines("mp4-h264-aac-timed-text.mp4");
    assert_eq!(lines.len(), 3, "{lines:?}");
    assert!(!lines[0].contains("left out"), "{lines:?}");
    assert!(!lines[1].contains("left out"), "{lines:?}");
    assert!(lines[2].ends_with(" (left out in mkv)"), "{lines:?}");
}

#[test]
fn a_stream_that_no_target_copies_keeps_its_short_mark() {
    let lines = stream_lines("mkv-h264-two-aac-subtitle.mkv");
    assert!(lines[3].ends_with(" (left out)"), "{lines:?}");
}
