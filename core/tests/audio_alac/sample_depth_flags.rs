use iqleb_core::audio::FRAME_FRAMES;

use super::support::{config, encode_all, signal, Kind};

fn shifted_bytes(packet: &[u8]) -> u32 {
    let bits = u32::from_be_bytes([packet[0], packet[1], packet[2], packet[3]]);
    (bits >> 10) & 0x3
}

#[test]
fn compressed_packets_declare_how_many_low_bytes_they_split_off() {
    for (depth, expected) in [(16, 0), (20, 0), (24, 1), (32, 2)] {
        for channels in [1, 2] {
            let samples = signal(Kind::Tone, depth, usize::from(channels), FRAME_FRAMES);
            let (_, packets) = encode_all(config(channels, depth), &samples);
            assert_eq!(shifted_bytes(&packets[0]), expected, "{depth} {channels}");
        }
    }
}
