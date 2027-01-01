use std::path::{Path, PathBuf};

use iqleb_core::video::{open_demuxer, Codec, Demuxer, StreamDetail, StreamInfo, VideoLimits};
use iqleb_core::{convert, ConvertOptions, OutputFormat};

use super::matroska_blocks::element;
use super::support::fixture;

const FRAMES_PER_BLOCK: usize = 8;

fn sound(path: &Path) -> (StreamInfo, Vec<(i64, Vec<u8>)>) {
    let mut demuxer = open_demuxer(path, &VideoLimits::default()).unwrap();
    let index = demuxer
        .info()
        .streams
        .iter()
        .position(|stream| matches!(stream.detail, StreamDetail::Audio(_)))
        .unwrap();
    let stream = demuxer.info().streams[index].clone();
    let mut packets = Vec::new();
    while let Some(packet) = demuxer.next_packet().unwrap() {
        if packet.stream == index {
            packets.push((stream.timebase.to_micros(packet.pts.unwrap()), packet.data));
        }
    }
    (stream, packets)
}

fn laced(source: &str, path: &Path) {
    let (stream, packets) = sound(&fixture(source));
    let StreamDetail::Audio(audio) = stream.detail else {
        unreachable!()
    };
    let codec_id: &[u8] = match stream.codec {
        Codec::Opus => b"A_OPUS",
        _ => b"A_VORBIS",
    };
    let picture = [
        element(&[0xD7], &[1]),
        element(&[0x83], &[1]),
        element(&[0x86], b"V_VP9"),
        element(
            &[0xE0],
            &[element(&[0xB0], &[64]), element(&[0xBA], &[48])].concat(),
        ),
    ]
    .concat();
    let settings = [
        element(&[0xB5], &f64::from(audio.sample_rate).to_be_bytes()),
        element(&[0x9F], &[audio.channels as u8]),
    ]
    .concat();
    let entry = [
        element(&[0xD7], &[2]),
        element(&[0x83], &[2]),
        element(&[0x86], codec_id),
        element(&[0x63, 0xA2], &stream.config.codec_private),
        element(&[0xE1], &settings),
    ]
    .concat();
    let mut cluster = element(&[0xE7], &[0]);
    cluster.extend(element(
        &[0xA3],
        b"\x81\0\0\x80\x82\x49\x83\x42\0\x03\xF0\x02\xF0",
    ));
    for group in packets.chunks(FRAMES_PER_BLOCK) {
        let mut block = vec![0x82];
        block.extend_from_slice(&((group[0].0 as f64 / 1000.0).round() as i16).to_be_bytes());
        block.extend_from_slice(&[0x82, (group.len() - 1) as u8]);
        for (_, data) in &group[..group.len() - 1] {
            block.extend(std::iter::repeat_n(255, data.len() / 255));
            block.push((data.len() % 255) as u8);
        }
        block.extend(group.iter().flat_map(|(_, data)| data.clone()));
        cluster.extend(element(&[0xA3], &block));
    }
    let tracks = [element(&[0xAE], &picture), element(&[0xAE], &entry)].concat();
    let segment = [
        element(&[0x16, 0x54, 0xAE, 0x6B], &tracks),
        element(&[0x1F, 0x43, 0xB6, 0x75], &cluster),
    ]
    .concat();
    let header = element(
        &[0x1A, 0x45, 0xDF, 0xA3],
        &element(&[0x42, 0x82], b"matroska"),
    );
    let file = [header, element(&[0x18, 0x53, 0x80, 0x67], &segment)].concat();
    std::fs::write(path, file).unwrap();
}

fn assert_same_times(source: &str, path: &Path) {
    let (_, wanted) = sound(&fixture(source));
    let (_, got) = sound(path);
    assert_eq!(wanted.len(), got.len());
    for (index, (wanted_packet, got_packet)) in wanted.iter().zip(&got).enumerate() {
        assert_eq!(wanted_packet.1, got_packet.1, "{path:?} packet {index}");
        let expected = wanted_packet.0 - wanted[0].0;
        let actual = got_packet.0 - got[0].0;
        assert!(
            (expected - actual).abs() <= 2_000,
            "{path:?} packet {index}: {actual} instead of {expected}"
        );
    }
}

fn converted(input: &Path, to: OutputFormat) -> PathBuf {
    let output = input.with_extension(format!("out.{}", to.extension()));
    let options = ConvertOptions {
        to,
        ..Default::default()
    };
    convert(input, &output, &options, |_| {}).unwrap();
    output
}

#[test]
fn laced_opus_frames_keep_their_times() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("in.mkv");
    laced("mkv-vp9-opus-chapters.mkv", &input);
    assert_same_times("mkv-vp9-opus-chapters.mkv", &input);
    for to in [OutputFormat::Mp4, OutputFormat::Webm] {
        assert_same_times("mkv-vp9-opus-chapters.mkv", &converted(&input, to));
    }
}

#[test]
fn a_block_with_one_frame_states_how_long_it_lasts() {
    for name in ["mkv-vp9-opus-chapters.mkv", "webm-vp8-vorbis.webm"] {
        let mut demuxer = open_demuxer(&fixture(name), &VideoLimits::default()).unwrap();
        let streams = demuxer.info().streams.clone();
        let mut end = None;
        while let Some(packet) = demuxer.next_packet().unwrap() {
            if !matches!(streams[packet.stream].detail, StreamDetail::Audio(_)) {
                continue;
            }
            let start = packet.pts.unwrap();
            assert!(packet.duration > 0, "{name}: {start}");
            if let Some(end) = end {
                assert!(start.abs_diff(end) <= 1, "{name}: {start} after {end}");
            }
            end = Some(start + packet.duration as i64);
        }
    }
}

#[test]
fn laced_vorbis_decodes_to_the_same_sound() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("in.mkv");
    laced("webm-vp8-vorbis.webm", &input);
    let plain = dir.path().join("plain.webm");
    std::fs::copy(fixture("webm-vp8-vorbis.webm"), &plain).unwrap();
    let wav = |path: &Path| std::fs::read(converted(path, OutputFormat::Wav)).unwrap();
    assert_eq!(wav(&input), wav(&plain));
}

#[test]
fn laced_vorbis_frames_keep_their_times() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("in.mkv");
    laced("webm-vp8-vorbis.webm", &input);
    assert_same_times("webm-vp8-vorbis.webm", &input);
    let output = converted(&input, OutputFormat::Webm);
    assert_same_times("webm-vp8-vorbis.webm", &output);
}
