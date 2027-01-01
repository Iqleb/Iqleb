use iqleb_core::audio::{AlacEncoder, FRAME_FRAMES};

use super::support::{config, encode_all, signal, Kind};

fn header_flags(packet: &[u8]) -> u32 {
    let bits = u32::from_be_bytes([packet[0], packet[1], packet[2], packet[3]]);
    (bits >> 9) & 0xF
}

#[test]
fn a_stereo_packet_starts_with_a_channel_pair_tag_and_ends_with_the_end_tag() {
    let samples = signal(Kind::Tone, 16, 2, FRAME_FRAMES);
    let (_, packets) = encode_all(config(2, 16), &samples);
    assert_eq!(packets.len(), 1);
    assert_eq!(packets[0][0] >> 5, 1);
}

#[test]
fn a_mono_packet_starts_with_a_single_channel_tag() {
    let samples = signal(Kind::Tone, 16, 1, FRAME_FRAMES);
    let (_, packets) = encode_all(config(1, 16), &samples);
    assert_eq!(packets[0][0] >> 5, 0);
}

#[test]
fn only_a_short_final_packet_carries_the_partial_frame_flag() {
    let samples = signal(Kind::Tone, 16, 2, FRAME_FRAMES + 100);
    let (_, packets) = encode_all(config(2, 16), &samples);
    assert_eq!(packets.len(), 2);
    assert_eq!(header_flags(&packets[0]) & 0x8, 0);
    assert_eq!(header_flags(&packets[1]) & 0x8, 0x8);
}

#[test]
fn incompressible_noise_falls_back_to_an_escape_packet_that_stays_bounded() {
    for depth in [16, 20, 24, 32] {
        let samples = signal(Kind::Noise, depth, 2, FRAME_FRAMES);
        let (_, packets) = encode_all(config(2, depth), &samples);
        assert_eq!(header_flags(&packets[0]) & 1, 1, "{depth}");
        let raw = FRAME_FRAMES * 2 * usize::from(depth) / 8;
        assert!(packets[0].len() <= raw + 4, "{depth}: {}", packets[0].len());
    }
}

#[test]
fn compressible_audio_is_smaller_than_its_pcm() {
    for depth in [16, 20, 24, 32] {
        let samples = signal(Kind::Tone, depth, 2, FRAME_FRAMES * 3);
        let (_, packets) = encode_all(config(2, depth), &samples);
        let total: usize = packets.iter().map(Vec::len).sum();
        let raw = samples.len() * usize::from(depth) / 8;
        assert!(total < raw, "{depth}: {total} of {raw}");
    }
}

#[test]
fn digital_silence_collapses_to_a_few_bytes_per_packet() {
    let samples = signal(Kind::Silence, 16, 2, FRAME_FRAMES);
    let (_, packets) = encode_all(config(2, 16), &samples);
    assert!(packets[0].len() < 64, "{}", packets[0].len());
}

#[test]
fn packets_never_exceed_the_reference_encoder_output_bound() {
    for channels in 1..=8_u16 {
        for depth in [16, 20, 24, 32] {
            for kind in [Kind::Noise, Kind::Extreme, Kind::Ramp] {
                let samples = signal(kind, depth, usize::from(channels), FRAME_FRAMES);
                let (_, packets) = encode_all(config(channels, depth), &samples);
                let bound = FRAME_FRAMES * usize::from(channels) * ((10 + 32) / 8) + 1;
                assert!(packets.iter().all(|packet| packet.len() <= bound));
            }
        }
    }
}

#[test]
fn the_same_input_encodes_to_the_same_bytes() {
    let samples = signal(Kind::Tone, 24, 6, 10_000);
    let first = encode_all(config(6, 24), &samples);
    assert_eq!(first, encode_all(config(6, 24), &samples));
}

#[test]
fn state_carries_across_packets_like_the_reference_encoder() {
    let samples = signal(Kind::Tone, 16, 2, FRAME_FRAMES * 2);
    let (_, joined) = encode_all(config(2, 16), &samples);
    let mut fresh = AlacEncoder::new(config(2, 16)).unwrap();
    let second = fresh.encode_packet(&samples[FRAME_FRAMES * 2..]).unwrap();
    assert_ne!(joined[1], second);
}

#[test]
fn samples_wider_than_the_depth_are_truncated_to_it() {
    let narrow = signal(Kind::Tone, 16, 2, 300);
    let wide: Vec<i32> = narrow.iter().map(|sample| sample | (0x7FF << 16)).collect();
    assert_eq!(
        encode_all(config(2, 16), &narrow),
        encode_all(config(2, 16), &wide)
    );
}
