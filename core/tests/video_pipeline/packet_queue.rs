use iqleb_core::video::{Packet, PacketQueue, QueueFull};

use super::support::*;

fn packet(stream: usize, dts: i64, len: usize) -> Packet {
    Packet {
        stream,
        pts: Some(dts),
        dts: Some(dts),
        duration: 1,
        keyframe: true,
        data: vec![0; len],
    }
}

fn queue(packets: usize, bytes: usize) -> PacketQueue {
    PacketQueue::new(vec![VIDEO_TIMEBASE, AUDIO_TIMEBASE], packets, bytes)
}

#[test]
fn packets_leave_in_decode_time_order_across_streams_and_timebases() {
    let mut queue = queue(16, 1 << 20);
    for (stream, dts) in [(0, 3_000), (1, 1_024), (1, 2_048), (0, 6_000), (1, 3_072)] {
        queue.push(packet(stream, dts, 1)).unwrap();
    }

    let order: Vec<_> = std::iter::from_fn(|| queue.pop())
        .map(|p| (p.stream, p.dts.unwrap()))
        .collect();
    assert_eq!(
        order,
        vec![(1, 1_024), (0, 3_000), (1, 2_048), (1, 3_072), (0, 6_000)]
    );
    assert!(queue.is_empty());
}

#[test]
fn equal_times_leave_by_stream_index_and_one_stream_keeps_its_own_order() {
    let mut queue = queue(16, 1 << 20);
    queue.push(packet(1, 0, 1)).unwrap();
    queue.push(packet(0, 0, 1)).unwrap();
    queue.push(packet(0, 0, 2)).unwrap();

    let order: Vec<_> = std::iter::from_fn(|| queue.pop())
        .map(|p| (p.stream, p.data.len()))
        .collect();
    assert_eq!(order, vec![(0, 1), (0, 2), (1, 1)]);
}

#[test]
fn the_queue_is_bounded_by_packet_count_and_by_bytes() {
    let mut queue = queue(2, 1 << 20);
    queue.push(packet(0, 0, 1)).unwrap();
    queue.push(packet(0, 1, 1)).unwrap();
    assert!(queue.is_full());
    assert_eq!(queue.push(packet(0, 2, 1)), Err(QueueFull));
    queue.pop().unwrap();
    queue.push(packet(0, 2, 1)).unwrap();

    let mut bytes = self::queue(100, 10);
    bytes.push(packet(0, 0, 10)).unwrap();
    assert_eq!(bytes.bytes(), 10);
    assert_eq!(bytes.push(packet(0, 1, 1)), Err(QueueFull));
    bytes.pop().unwrap();
    assert_eq!(bytes.bytes(), 0);
}

#[test]
fn the_queue_reports_when_every_stream_has_a_packet_waiting() {
    let mut queue = queue(8, 1 << 20);
    assert!(!queue.has_every_stream());
    queue.push(packet(0, 0, 1)).unwrap();
    assert!(!queue.has_every_stream());
    queue.push(packet(1, 0, 1)).unwrap();
    assert!(queue.has_every_stream());
    assert_eq!(queue.len(), 2);
}

#[test]
fn a_badly_interleaved_file_still_remuxes_with_bounded_memory_and_per_stream_order() {
    let video = video_packets(0, 240, false);
    let audio = audio_packets(1, 240);
    let mut packets = video.clone();
    packets.extend(audio.clone());
    let run = Run {
        limits: iqleb_core::video::VideoLimits {
            queue_packets: 8,
            ..Default::default()
        },
        ..Run::default()
    };
    let converted = convert(&standard_info(), &packets, &run);
    let report = converted.result.unwrap();

    let (_, copied) = read_back(&converted.output);
    let copied_video: Vec<_> = copied.iter().filter(|p| p.stream == 0).cloned().collect();
    let copied_audio: Vec<_> = copied.iter().filter(|p| p.stream == 1).cloned().collect();
    assert_eq!(copied_video, video);
    assert_eq!(copied_audio, audio);
    assert_eq!(report.packets_copied, packets.len() as u64);
    assert!(report.peak_memory_bytes < 8 * 200);
}
