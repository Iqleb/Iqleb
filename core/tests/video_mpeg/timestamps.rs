use iqleb_core::video::{Container, VideoLimits, VideoOptions};
use iqleb_core::ConversionCancellation;

use super::support::*;
use super::ts_edit::Ts;

const WRAP: u64 = 1 << 33;

fn assert_monotonic(read: &Read) {
    for stream in 0..read.info.streams.len() {
        let mut last = i64::MIN;
        for packet in stream_packets(&read.packets, stream) {
            let dts = packet.dts.or(packet.pts).unwrap();
            assert!(
                dts >= last,
                "stream {stream} goes back from {last} to {dts}"
            );
            assert!(packet.pts.unwrap() >= dts);
            last = dts;
        }
    }
}

#[test]
fn the_rollover_fixture_really_crosses_the_33_bit_boundary() {
    let ts = fixture_ts("ts-pts-rollover.ts");
    let stamps = ts.timestamps(ts.video_pid());
    assert!(stamps.iter().any(|value| *value > WRAP - 90_000));
    assert!(stamps.iter().any(|value| *value < 90_000 * 5));
}

#[test]
fn timestamps_stay_monotonic_and_the_duration_is_whole_across_the_rollover() {
    let read = read_all(&fixture("ts-pts-rollover.ts"), &VideoLimits::default()).unwrap();
    assert_monotonic(&read);
    let video = stream_packets(&read.packets, 0);
    let last = video.last().unwrap();
    let micros = read.info.streams[0].timebase.to_micros(last.pts.unwrap());
    assert!((micros - 6_000_000).abs() < 100_000, "{micros}");
    let audio = stream_packets(&read.packets, 1);
    let end = read.info.streams[1]
        .timebase
        .to_micros(audio.last().unwrap().pts.unwrap());
    assert!((end - 6_194_667).abs() < 50_000, "{end}");
    assert_eq!(read.damage.total(), 0);
}

#[test]
fn a_remux_across_the_rollover_has_the_right_duration() {
    let remuxed = remux(&fixture("ts-pts-rollover.ts"), Container::Mkv);
    let report = remuxed.result.unwrap();
    assert!((report.presented_micros as i64 - 6_000_000).abs() < 300_000);
}

fn reset_second_half(ts: &mut Ts, delta: i64) {
    let video = ts.video_pid();
    let audio = ts.audio_pid();
    for pid in [video, audio] {
        let indices = ts.indices_of(pid);
        let half = indices.len() / 2;
        for index in indices[half..].iter().copied() {
            if ts.starts_unit(index) {
                ts.patch_timestamps(index, delta);
            }
        }
    }
}

#[test]
fn a_timestamp_reset_is_reported_and_the_timeline_stays_monotonic() {
    let mut ts = fixture_ts("ts-h264-aac-adts.ts");
    reset_second_half(&mut ts, -450_000);
    let read = read_bytes(&ts.bytes(), "reset.ts").unwrap();
    assert!(read.damage.discontinuities >= 2, "{:?}", read.damage);
    assert_monotonic(&read);
    let video = stream_packets(&read.packets, 0);
    assert_eq!(video.len(), 20);
    let end = read.info.streams[0]
        .timebase
        .to_micros(video.last().unwrap().pts.unwrap());
    assert!((1_800_000..2_300_000).contains(&end), "{end}");
}

#[test]
fn a_long_forward_gap_is_closed_and_reported() {
    let mut ts = fixture_ts("ts-h264-aac-adts.ts");
    reset_second_half(&mut ts, 90_000 * 600);
    let read = read_bytes(&ts.bytes(), "gap.ts").unwrap();
    assert!(read.damage.discontinuities >= 2, "{:?}", read.damage);
    assert_monotonic(&read);
    let video = stream_packets(&read.packets, 0);
    let end = read.info.streams[0]
        .timebase
        .to_micros(video.last().unwrap().pts.unwrap());
    assert!(end < 2_500_000, "{end}");
}

#[test]
fn a_discontinuity_note_reaches_the_report_and_fail_on_loss_refuses() {
    let mut ts = fixture_ts("ts-h264-aac-adts.ts");
    reset_second_half(&mut ts, -450_000);
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("reset.ts");
    std::fs::write(&input, ts.bytes()).unwrap();
    let remuxed = remux(&input, Container::Mp4);
    let report = remuxed.result.unwrap();
    let note = report
        .notes
        .iter()
        .find(|note| note.code() == "video-stream-damage")
        .expect("a damage note");
    assert!(
        note.sentence().contains("timestamp discontinuit"),
        "{}",
        note.sentence()
    );
    let strict = remux_with(
        &input,
        Container::Mp4,
        &VideoLimits::default(),
        &VideoOptions {
            fail_on_loss: true,
            ..VideoOptions::default()
        },
        &ConversionCancellation::new(),
    );
    assert_eq!(refusal_kind(&strict.result), "video-fidelity-loss");
    assert!(!strict.output.exists());
}
