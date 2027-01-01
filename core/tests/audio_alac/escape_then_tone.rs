use iqleb_core::audio::{AlacEncoder, FRAME_FRAMES};

use super::support::{config, fnv, signal, Kind};

fn partial_noise(frames: usize) -> Vec<i32> {
    let mut state = (frames as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
    (0..frames)
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            ((state >> 11) as i64 % (1 << 22) - (1 << 21)) as i32
        })
        .collect()
}

fn stereo_noise_23_bits() -> Vec<i32> {
    let mut state = 0x9E37_79B9_7F4A_7C15_u64 ^ 23;
    (0..FRAME_FRAMES * 2)
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            ((state >> 11) as i64 % (1 << 23) - (1 << 22)) as i32
        })
        .collect()
}

fn chord(channels: usize, frames: usize) -> Vec<i32> {
    let top = 8_388_607.0;
    (0..frames)
        .flat_map(|frame| {
            (0..channels).map(move |channel| {
                let t = frame as f64 * (1.0 + 0.1 * channel as f64);
                let v = (t * 0.01).sin() * 0.3
                    + (t * 0.037).sin() * 0.2
                    + (t * 0.11).sin() * 0.1
                    + (t * 0.31).sin() * 0.05;
                (v * top) as i32
            })
        })
        .collect()
}

fn packets_after(channels: u16, first: &[i32]) -> Vec<u8> {
    let mut encoder = AlacEncoder::new(config(channels, 24)).unwrap();
    encoder.encode_packet(first).unwrap();
    let mut bytes = Vec::new();
    for _ in 0..2 {
        let next = chord(usize::from(channels), FRAME_FRAMES);
        bytes.extend(encoder.encode_packet(&next).unwrap());
    }
    bytes
}

#[test]
fn the_packets_after_an_escaped_24_bit_stereo_noise_packet_is_pinned() {
    let packet = packets_after(2, &stereo_noise_23_bits());
    assert_eq!(fnv(&packet), 9_024_814_352_199_828_744);
}

#[test]
fn the_packets_after_an_escaped_24_bit_mono_noise_packet_is_pinned() {
    let noise = signal(Kind::Noise, 24, 1, FRAME_FRAMES);
    let packet = packets_after(1, &noise);
    assert_eq!(fnv(&packet), 1_124_894_598_644_415_894);
}

#[test]
fn the_packets_after_an_escaped_partial_mono_packet_is_pinned() {
    let packet = packets_after(1, &partial_noise(1245));
    assert_eq!(fnv(&packet), 12_540_349_723_569_143_671);
}
