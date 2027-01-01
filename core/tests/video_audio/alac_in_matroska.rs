use std::path::{Path, PathBuf};

use iqleb_core::video::{open_demuxer, Demuxer, StreamDetail, StreamKind, VideoLimits};
use iqleb_core::{convert, ConvertOptions, OutputFormat};

use super::support::*;

const SOURCE: &str = "mov-mpeg4-alac.mov";
const PACKET_SAMPLES: u64 = 4096;
const RATE: u64 = 48_000;

fn element(id: &[u8], body: &[u8]) -> Vec<u8> {
    let mut out = id.to_vec();
    out.push(0x01);
    out.extend_from_slice(&(body.len() as u64).to_be_bytes()[1..]);
    out.extend_from_slice(body);
    out
}

fn matroska(path: &Path, start_ms: u64, gap_ms: u64) {
    write_matroska(path, start_ms, gap_ms, 1, &[]);
}

fn write_matroska(path: &Path, start_ms: u64, gap_ms: u64, per_block: usize, layout: &[u8]) {
    let demuxer = open_demuxer(&fixture(SOURCE), &VideoLimits::default()).unwrap();
    let stream = demuxer
        .info()
        .streams
        .iter()
        .find(|s| s.kind() == StreamKind::Audio)
        .unwrap()
        .clone();
    let StreamDetail::Audio(audio) = stream.detail else {
        unreachable!()
    };
    let sound = [
        element(&[0xB5], &f64::from(audio.sample_rate).to_be_bytes()),
        element(&[0x9F], &[audio.channels as u8]),
    ]
    .concat();
    let entry = [
        element(&[0xD7], &[1]),
        element(&[0x83], &[2]),
        element(&[0x86], b"A_ALAC"),
        element(
            &[0x63, 0xA2],
            &[&stream.config.codec_private, layout].concat(),
        ),
        element(&[0xE1], &sound),
    ]
    .concat();
    let mut cluster = element(&[0xE7], &[0]);
    let packets = audio_packets(&fixture(SOURCE), None);
    for (block_index, group) in packets.chunks(per_block).enumerate() {
        let index = block_index * per_block;
        let later = if index >= 6 { gap_ms } else { 0 };
        let time = (index as u64 * PACKET_SAMPLES * 1000 + RATE / 2) / RATE + start_ms + later;
        let mut block = vec![0x81];
        block.extend_from_slice(&(time as i16).to_be_bytes());
        if per_block == 1 {
            block.push(0x80);
        } else {
            block.extend_from_slice(&[0x82, (group.len() - 1) as u8]);
            for packet in &group[..group.len() - 1] {
                block.extend(std::iter::repeat_n(255, packet.data.len() / 255));
                block.push((packet.data.len() % 255) as u8);
            }
        }
        block.extend(group.iter().flat_map(|packet| packet.data.clone()));
        cluster.extend(element(&[0xA3], &block));
    }
    let segment = [
        element(&[0x16, 0x54, 0xAE, 0x6B], &element(&[0xAE], &entry)),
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

fn converted(input: &Path, name: &str, to: OutputFormat) -> PathBuf {
    let output = input.with_file_name(name);
    let options = ConvertOptions {
        to,
        ..Default::default()
    };
    convert(input, &output, &options, |_| {}).unwrap();
    output
}

fn samples(path: &Path) -> Vec<u8> {
    let bytes = std::fs::read(path).unwrap();
    let at = bytes.windows(4).position(|w| w == b"data").unwrap();
    bytes[at + 8..].to_vec()
}

fn expected() -> Vec<u8> {
    let done = extract(SOURCE, OutputFormat::Wav);
    done.result.unwrap();
    samples(&done.output)
}

#[test]
fn alac_with_millisecond_times_decodes_to_every_sample() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("in.mkv");
    matroska(&input, 0, 0);
    let wav = converted(&input, "out.wav", OutputFormat::Wav);
    assert_eq!(samples(&wav), expected());
}

#[test]
fn alac_packets_that_share_a_block_decode_to_every_sample() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("in.mkv");
    write_matroska(&input, 0, 0, 5, &[]);
    let wav = converted(&input, "out.wav", OutputFormat::Wav);
    assert_eq!(samples(&wav), expected());
}

#[test]
fn alac_whose_private_data_ends_in_a_channel_layout_keeps_its_length() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("in.mkv");
    let stereo = (101_u32 << 16 | 2).to_be_bytes();
    let layout = [
        &24_u32.to_be_bytes()[..],
        b"chan",
        &[0; 4],
        &stereo,
        &[0; 8],
    ]
    .concat();
    write_matroska(&input, 0, 0, 1, &layout);
    let wav = converted(&input, "out.wav", OutputFormat::Wav);
    assert_eq!(samples(&wav), expected());
    let copy = converted(&input, "copy.m4a", OutputFormat::M4a);
    let again = converted(&copy, "again.wav", OutputFormat::Wav);
    assert_eq!(samples(&again), expected());
}

#[test]
fn a_copy_of_alac_with_millisecond_times_can_be_read_again() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("in.mkv");
    matroska(&input, 0, 0);
    let copy = converted(&input, "copy.m4a", OutputFormat::M4a);
    let wav = converted(&copy, "out.wav", OutputFormat::Wav);
    assert_eq!(samples(&wav), expected());
}

#[test]
fn alac_that_starts_late_or_pauses_keeps_its_place() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("in.mkv");
    matroska(&input, 250, 500);
    let copy = converted(&input, "copy.m4a", OutputFormat::M4a);
    let mut demuxer = open_demuxer(&copy, &VideoLimits::default()).unwrap();
    let mut times = Vec::new();
    while let Some(packet) = demuxer.next_packet().unwrap() {
        times.push(packet.pts.unwrap());
    }
    assert_eq!(times[5] - times[0], 5 * 4096);
    assert_eq!(times[6] - times[0], 6 * 4096 + 24_000);
    assert_eq!(times[11] - times[6], 5 * 4096);
    let segments = &demuxer.info().streams[0].edit_list;
    assert_eq!(segments[0].media_time, -1);
    assert_eq!(segments[0].duration, 12_000);
}
