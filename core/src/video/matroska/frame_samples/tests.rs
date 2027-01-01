use std::path::Path;

use super::super::super::pipeline::Demuxer;
use super::super::super::VideoLimits;
use super::super::MatroskaDemuxer;
use super::*;

fn count(frame: &[u8]) -> u32 {
    FrameSamples::new(&Codec::Opus, &[]).unwrap().count(frame)
}

fn toc(configuration: u8, code: u8) -> u8 {
    configuration << 3 | code
}

#[test]
fn an_opus_frame_length_follows_its_configuration() {
    let lengths = |range: std::ops::Range<u8>| -> Vec<u32> {
        range.map(|value| count(&[toc(value, 0)])).collect()
    };
    for first in [0, 4, 8] {
        assert_eq!(lengths(first..first + 4), [480, 960, 1920, 2880]);
    }
    for first in [12, 14] {
        assert_eq!(lengths(first..first + 2), [480, 960]);
    }
    for first in [16, 20, 24, 28] {
        assert_eq!(lengths(first..first + 4), [120, 240, 480, 960]);
    }
}

#[test]
fn an_opus_packet_counts_every_frame_it_holds() {
    assert_eq!(count(&[toc(31, 1)]), 1920);
    assert_eq!(count(&[toc(31, 2)]), 1920);
    assert_eq!(count(&[toc(31, 3), 0x80 | 5]), 4800);
    assert_eq!(count(&[toc(31, 3), 63]), 5760);
    assert_eq!(count(&[toc(31, 3)]), 0);
    assert_eq!(count(&[]), 0);
}

fn vorbis(name: &str) -> (Vec<u8>, Vec<(i64, Vec<u8>)>) {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/video")
        .join(name);
    let mut demuxer = MatroskaDemuxer::open(&path, &VideoLimits::default()).unwrap();
    let index = demuxer
        .info()
        .streams
        .iter()
        .position(|stream| stream.codec == Codec::Vorbis)
        .unwrap();
    let stream = demuxer.info().streams[index].clone();
    let mut packets = Vec::new();
    while let Some(packet) = demuxer.next_packet().unwrap() {
        if packet.stream == index {
            packets.push((stream.timebase.to_micros(packet.pts.unwrap()), packet.data));
        }
    }
    (stream.config.codec_private, packets)
}

#[test]
fn vorbis_packets_add_up_to_the_times_the_file_states() {
    for name in ["webm-vp8-vorbis.webm", "webm-av1-vorbis-hdr.webm"] {
        let (private, packets) = vorbis(name);
        let samples = FrameSamples::new(&Codec::Vorbis, &private).unwrap();
        let mut total = 0_i64;
        let first = packets[0].0;
        for (time, data) in &packets {
            let expected = total * 1_000_000 / i64::from(samples.rate());
            assert!((time - first - expected).abs() <= 1_000, "{name}: {time}");
            total += i64::from(samples.count(data));
        }
        assert!(total > i64::from(samples.rate()) / 2);
    }
}

#[test]
fn a_vorbis_header_that_cannot_be_read_gives_no_count() {
    let (private, _) = vorbis("webm-vp8-vorbis.webm");
    assert!(FrameSamples::new(&Codec::Vorbis, &[]).is_none());
    for length in 0..64 {
        assert!(FrameSamples::new(&Codec::Vorbis, &private[..length]).is_none());
    }
    let mut blank = private;
    let from = blank.len() - 40;
    blank[from..].fill(0);
    assert!(FrameSamples::new(&Codec::Vorbis, &blank).is_none());
}

#[test]
fn a_vorbis_packet_that_is_not_sound_counts_nothing() {
    let (private, _) = vorbis("webm-vp8-vorbis.webm");
    let samples = FrameSamples::new(&Codec::Vorbis, &private).unwrap();
    assert_eq!(samples.count(&[]), 0);
    assert_eq!(samples.count(&[0x01]), 0);
}
