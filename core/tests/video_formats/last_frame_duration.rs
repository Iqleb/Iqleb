use std::io::Cursor;

use iqleb_core::video::{
    open_demuxer, Container, Demuxer, MatroskaMuxer, Muxer, Packet, StreamKind, VideoLimits,
};

use super::support::fixture;

const FRAME: u64 = 9_000;

fn written(durations: &[u64]) -> Vec<u8> {
    written_with_sound(durations, 0)
}

fn written_with_sound(durations: &[u64], sounds: u64) -> Vec<u8> {
    let demuxer = open_demuxer(&fixture("mp4-h264-aac.mp4"), &VideoLimits::default()).unwrap();
    let mut info = demuxer.info().clone();
    info.streams
        .retain(|s| s.kind() == StreamKind::Video || sounds > 0);
    info.streams[0].edit_list.clear();
    info.streams[0].timebase.num = 1;
    info.streams[0].timebase.den = 90_000;
    let mut muxer = MatroskaMuxer::new(Container::Mkv);
    let mut sink = Cursor::new(Vec::new());
    muxer.begin(&mut sink, &info).unwrap();
    let mut time = 0;
    for (index, duration) in durations.iter().enumerate() {
        let packet = Packet {
            stream: 0,
            pts: Some(time),
            dts: Some(time),
            duration: *duration,
            keyframe: index == 0,
            data: vec![index as u8; 8],
        };
        muxer.write_packet(&mut sink, &packet).unwrap();
        time += *duration as i64;
    }
    for index in 0..sounds {
        let at = (index * 1_024) as i64;
        let packet = Packet {
            stream: 1,
            pts: Some(at),
            dts: Some(at),
            duration: 1_024,
            keyframe: true,
            data: vec![0xAB; 4],
        };
        muxer.write_packet(&mut sink, &packet).unwrap();
    }
    muxer.finish(&mut sink).unwrap();
    sink.into_inner()
}

fn read(bytes: &[u8]) -> Vec<Packet> {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("out.mkv");
    std::fs::write(&path, bytes).unwrap();
    let mut demuxer = open_demuxer(&path, &VideoLimits::default()).unwrap();
    std::iter::from_fn(|| demuxer.next_packet().unwrap()).collect()
}

fn block_groups(bytes: &[u8]) -> usize {
    bytes.windows(2).filter(|at| at == &[0x9B, 0x81]).count()
        + bytes.windows(2).filter(|at| at == &[0x9B, 0x82]).count()
}

#[test]
fn a_held_last_frame_keeps_its_duration_and_stays_a_delta_frame() {
    let packets = read(&written(&[FRAME, FRAME, 8 * FRAME]));
    let last = packets.last().unwrap();
    assert_eq!(last.duration, 80_000);
    assert!(!last.keyframe);
    assert_eq!(last.data, vec![2; 8]);
}

#[test]
fn a_small_change_of_duration_adds_nothing() {
    let jitter = [FRAME, FRAME + FRAME / 10, FRAME, FRAME + FRAME / 10];
    assert_eq!(block_groups(&written(&jitter)), 0);
}

#[test]
fn a_constant_rate_is_written_as_simple_blocks() {
    assert_eq!(block_groups(&written(&[FRAME; 4])), 0);
}

#[test]
fn the_duration_survives_sound_that_runs_on_past_the_held_frame() {
    let packets = read(&written_with_sound(&[FRAME, FRAME, 8 * FRAME], 200));
    let last = packets.iter().rfind(|p| p.stream == 0).unwrap();
    assert_eq!(last.duration, 80_000);
}
