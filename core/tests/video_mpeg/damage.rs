use iqleb_core::video::{Container, VideoLimits, VideoOptions};
use iqleb_core::ConversionCancellation;

use super::support::*;
use super::ts_edit::Ts;

fn middle_payload_packet(ts: &Ts, pid: u16) -> usize {
    let indices: Vec<usize> = ts
        .indices_of(pid)
        .into_iter()
        .filter(|index| !ts.starts_unit(*index) && ts.payload_offset(*index).is_some())
        .collect();
    indices[indices.len() / 2]
}

#[test]
fn a_lost_packet_is_counted_as_a_continuity_error_and_the_file_still_converts() {
    let mut ts = fixture_ts("ts-h264-aac-adts.ts");
    let lost = middle_payload_packet(&ts, ts.video_pid());
    ts.units.remove(lost);
    let read = read_bytes(&ts.bytes(), "lost.ts").unwrap();
    assert!(read.damage.continuity_errors >= 1, "{:?}", read.damage);
    assert!(read.packets.len() > 100);
}

#[test]
fn a_duplicated_packet_is_ignored() {
    let mut ts = fixture_ts("ts-h264-aac-adts.ts");
    let index = middle_payload_packet(&ts, ts.audio_pid());
    let copy = ts.units[index].clone();
    ts.units.insert(index + 1, copy);
    let clean = read_all(&fixture("ts-h264-aac-adts.ts"), &VideoLimits::default()).unwrap();
    let read = read_bytes(&ts.bytes(), "dup.ts").unwrap();
    assert_eq!(read.damage.continuity_errors, 0);
    assert_eq!(read.packets.len(), clean.packets.len());
}

#[test]
fn a_packet_flagged_as_damaged_is_counted_and_skipped() {
    let mut ts = fixture_ts("ts-h264-aac-adts.ts");
    let index = middle_payload_packet(&ts, ts.video_pid());
    ts.packet_mut(index)[1] |= 0x80;
    let read = read_bytes(&ts.bytes(), "tei.ts").unwrap();
    assert!(read.damage.bad_packets >= 1, "{:?}", read.damage);
}

#[test]
fn bytes_between_packets_are_skipped_until_the_stream_resynchronises() {
    let ts = fixture_ts("ts-h264-aac-adts.ts");
    let index = ts.units.len() / 2;
    let mut bytes: Vec<u8> = ts.units[..index].concat();
    bytes.extend(std::iter::repeat_n(0xAA, 333));
    bytes.extend(ts.units[index..].concat());
    let clean = read_all(&fixture("ts-h264-aac-adts.ts"), &VideoLimits::default()).unwrap();
    let read = read_bytes(&bytes, "garbage.ts").unwrap();
    assert!(read.damage.bad_packets >= 1, "{:?}", read.damage);
    assert!(read.packets.len() + 3 >= clean.packets.len());
}

#[test]
fn damage_reaches_the_report_as_a_note_with_a_count() {
    let mut ts = fixture_ts("ts-h264-aac-adts.ts");
    let lost = middle_payload_packet(&ts, ts.audio_pid());
    ts.units.remove(lost);
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("lost.ts");
    std::fs::write(&input, ts.bytes()).unwrap();
    let remuxed = remux(&input, Container::Mkv);
    let report = remuxed.result.unwrap();
    let note = report
        .notes
        .iter()
        .find(|note| note.code() == "video-stream-damage")
        .expect("a damage note");
    assert!(
        note.sentence().contains("lost continuity counter"),
        "{}",
        note.sentence()
    );
    assert!(note.detail().count.unwrap() >= 1);
    assert!(remuxed.output.exists());
}

#[test]
fn fail_on_loss_refuses_a_damaged_source_and_writes_nothing() {
    let mut ts = fixture_ts("ts-h264-aac-adts.ts");
    let lost = middle_payload_packet(&ts, ts.audio_pid());
    ts.units.remove(lost);
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("lost.ts");
    std::fs::write(&input, ts.bytes()).unwrap();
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

#[test]
fn a_recording_cut_short_converts_what_it_holds() {
    let bytes = std::fs::read(fixture("ts-h264-aac-adts.ts")).unwrap();
    let cut = bytes.len() * 3 / 5 / 188 * 188 + 77;
    let read = read_bytes(&bytes[..cut], "short.ts").unwrap();
    assert!(!read.packets.is_empty());
    assert!(read.packets.len() < 115);
}

#[test]
fn damage_that_never_recovers_is_refused_within_the_resync_budget() {
    let ts = fixture_ts("ts-h264-aac-adts.ts");
    let keep = ts.units.len() / 3;
    let mut bytes: Vec<u8> = ts.units[..keep].concat();
    bytes.extend((0..64 * 1024_usize).map(|i| (i * 31 % 251) as u8 | 1));
    let limits = VideoLimits {
        max_resync_bytes: 4096,
        ..VideoLimits::default()
    };
    let error = read_bytes_with(&bytes, "wreck.ts", &limits);
    let error = match error {
        Ok(read) => panic!("read {} packets", read.packets.len()),
        Err(error) => error.to_string(),
    };
    assert!(error.contains("lost packet sync"), "{error}");
}

#[test]
fn leading_frames_before_the_first_keyframe_are_dropped_and_counted() {
    let ts = fixture_ts("ts-h264-aac-adts.ts");
    let video = ts.video_pid();
    let units: Vec<usize> = ts
        .indices_of(video)
        .into_iter()
        .filter(|i| ts.starts_unit(*i))
        .collect();
    let (first_unit, second_unit) = (units[0], units[1]);
    let mut bytes = Vec::new();
    for (index, unit) in ts.units.iter().enumerate() {
        let is_first_picture = ts.pid(index) == video && index >= first_unit && index < second_unit;
        if !is_first_picture {
            bytes.extend_from_slice(unit);
        }
    }
    let read = read_bytes(&bytes, "headless.ts").unwrap();
    assert!(read.damage.leading_frames >= 1, "{:?}", read.damage);
    assert!(read.packets[0].keyframe || read.packets[0].stream != 0);
}
