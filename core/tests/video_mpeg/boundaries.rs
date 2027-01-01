use iqleb_core::video::{CodecError, Container, StructureLimit, VideoLimits, VideoOptions};
use iqleb_core::ConversionCancellation;

use super::support::*;

const PACK_HEADER: [u8; 14] = [0, 0, 1, 0xBA, 0x44, 0, 4, 0, 4, 1, 1, 0x89, 0xC3, 0xF8];

fn private_packet(id: u8) -> Vec<u8> {
    let body = [0x80, 0x00, 0x00, id, 0xAA];
    let mut packet = vec![0, 0, 1, 0xBD, 0, body.len() as u8];
    packet.extend_from_slice(&body);
    packet
}

fn program_stream(ids: &[u8], tail: &[u8]) -> Vec<u8> {
    let mut bytes = PACK_HEADER.to_vec();
    for &id in ids {
        bytes.extend(private_packet(id));
    }
    bytes.extend_from_slice(tail);
    bytes
}

fn limited(max_streams: usize) -> VideoLimits {
    VideoLimits {
        max_streams,
        ..VideoLimits::default()
    }
}

#[test]
fn a_program_stream_with_exactly_the_stream_limit_is_read() {
    let bytes = program_stream(&[0x40, 0x41, 0x42], &[]);
    let read = read_bytes_with(&bytes, "limit.mpg", &limited(3)).unwrap();
    assert_eq!(read.info.streams.len(), 3);
}

#[test]
fn one_stream_more_than_the_limit_is_refused_as_a_stream_limit() {
    let bytes = program_stream(&[0x40, 0x41, 0x42, 0x43], &[]);
    let refused = read_bytes_with(&bytes, "over.mpg", &limited(3));
    assert!(matches!(
        refused,
        Err(CodecError::Limit(StructureLimit::Streams(3)))
    ));
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("over.mpg");
    std::fs::write(&path, &bytes).unwrap();
    let remuxed = remux_with(
        &path,
        Container::Mkv,
        &limited(3),
        &VideoOptions::default(),
        &ConversionCancellation::new(),
    );
    assert_eq!(refusal_kind(&remuxed.result), "video-stream-limit");
}

#[test]
fn a_start_code_without_its_stream_id_at_the_end_of_a_program_stream_is_dropped_as_damage() {
    let bytes = program_stream(&[0x40], &[0xFF, 0xFF, 0, 0, 1]);
    let read = read_bytes(&bytes, "cut.mpg").unwrap();
    assert_eq!(read.info.streams.len(), 1);
    assert_eq!(read.damage.bad_packets, 1);
}
