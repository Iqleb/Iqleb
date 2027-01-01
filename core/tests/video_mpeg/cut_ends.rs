use iqleb_core::video::{Container, VideoLimits, VideoOptions};
use iqleb_core::ConversionCancellation;

use super::support::*;

const TRANSPORT: [(&str, usize); 2] = [
    ("ts-h264-aac-adts.ts", 188),
    ("m2ts-avchd-h264-ac3.m2ts", 192),
];
const PROGRAM: [&str; 2] = ["vob-mpeg2-ac3.vob", "mpg-mpeg2-mp2.mpg"];
const PARITY: usize = 16;

fn bad_packets(bytes: &[u8], name: &str) -> u64 {
    read_bytes(bytes, name)
        .unwrap_or_else(|error| panic!("{name}, {} bytes: {error}", bytes.len()))
        .damage
        .bad_packets
}

fn with_parity(bytes: &[u8]) -> Vec<u8> {
    bytes
        .chunks(188)
        .flat_map(|packet| packet.iter().copied().chain([0x55; PARITY]))
        .collect()
}

fn element_ends(bytes: &[u8]) -> Vec<usize> {
    let mut ends = Vec::new();
    let mut at = 0;
    while at + 4 <= bytes.len() {
        at += match bytes[at + 3] {
            0xBA if bytes[at + 4] >> 6 == 1 => 14 + usize::from(bytes[at + 13] & 7),
            0xBA => 12,
            0xB9 => 4,
            _ => 6 + usize::from(u16::from_be_bytes([bytes[at + 4], bytes[at + 5]])),
        };
        ends.push(at);
    }
    ends
}

fn all_transport_streams() -> Vec<(&'static str, usize, Vec<u8>)> {
    let mut streams: Vec<_> = TRANSPORT
        .iter()
        .map(|(name, stride)| (*name, *stride, std::fs::read(fixture(name)).unwrap()))
        .collect();
    let parity = with_parity(&streams[0].2);
    streams.push(("parity.ts", 188 + PARITY, parity));
    streams
}

#[test]
fn a_transport_stream_cut_inside_a_packet_counts_one_damaged_packet() {
    for (name, stride, bytes) in all_transport_streams() {
        let whole = bad_packets(&bytes, name);
        let start = bytes.len() / stride / 2 * stride;
        for lost in [1, stride / 2, stride - 1] {
            assert_eq!(
                bad_packets(&bytes[..start + stride - lost], name),
                whole + 1,
                "{name} without {lost} bytes of a packet"
            );
        }
        assert_eq!(
            bad_packets(&bytes[..start], name),
            whole,
            "{name} between packets"
        );
    }
}

#[test]
fn a_program_stream_cut_inside_an_element_counts_one_damaged_packet() {
    for name in PROGRAM {
        let bytes = std::fs::read(fixture(name)).unwrap();
        let whole = bad_packets(&bytes, name);
        let ends = element_ends(&bytes);
        assert_eq!(ends.last(), Some(&bytes.len()), "{name}");
        let middle = ends.len() / 2;
        for pair in ends[middle..middle + 6].windows(2) {
            let (start, end) = (pair[0], pair[1]);
            for cut in [start + 3, start + 5, start + 11, end - 1] {
                assert_eq!(
                    bad_packets(&bytes[..cut], name),
                    whole + 1,
                    "{name} cut at {cut} between {start} and {end}"
                );
            }
            assert_eq!(
                bad_packets(&bytes[..start], name),
                whole,
                "{name} at {start}"
            );
        }
    }
}

#[test]
fn an_mpeg_1_pack_header_at_the_end_is_whole() {
    let mut bytes = std::fs::read(fixture("vob-mpeg2-ac3.vob")).unwrap();
    let whole = bad_packets(&bytes, "pack.vob");
    bytes.extend([0, 0, 1, 0xBA, 0x21, 0, 1, 0, 1, 0x80, 0, 1]);
    assert_eq!(bad_packets(&bytes, "pack.vob"), whole);
    bytes.pop();
    assert_eq!(bad_packets(&bytes, "pack.vob"), whole + 1);
}

#[test]
fn zero_padding_at_the_end_is_not_damage() {
    for name in [TRANSPORT[0].0, TRANSPORT[1].0, PROGRAM[0], PROGRAM[1]] {
        let mut bytes = std::fs::read(fixture(name)).unwrap();
        let whole = bad_packets(&bytes, name);
        bytes.extend([0; 3]);
        assert_eq!(bad_packets(&bytes, name), whole, "{name}");
    }
}

#[test]
fn a_cut_end_reaches_the_report_and_fail_on_loss_refuses_it() {
    for name in [TRANSPORT[0].0, PROGRAM[0]] {
        let bytes = std::fs::read(fixture(name)).unwrap();
        let directory = tempfile::tempdir().unwrap();
        let input = directory.path().join(name);
        std::fs::write(&input, &bytes[..bytes.len() - 9]).unwrap();
        let report = remux(&input, Container::Mkv).result.unwrap();
        assert!(
            report
                .notes
                .iter()
                .any(|note| note.code() == "video-stream-damage"),
            "{name}"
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
        assert_eq!(
            refusal_kind(&strict.result),
            "video-fidelity-loss",
            "{name}"
        );
        assert!(!strict.output.exists(), "{name}");
    }
}
