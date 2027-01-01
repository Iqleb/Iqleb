use iqleb_core::audio::{AlacEncoder, FRAME_FRAMES};

use super::support::config;

fn bits(bytes: &[u8], from: usize, count: usize) -> u32 {
    (from..from + count).fold(0, |value, at| {
        (value << 1) | u32::from(bytes[at / 8] >> (7 - at % 8) & 1)
    })
}

#[test]
fn a_silent_mono_packet_carries_the_reference_initial_predictor_coefficients() {
    let mut encoder = AlacEncoder::new(config(1, 16)).unwrap();
    let packet = encoder.encode_packet(&vec![0; FRAME_FRAMES]).unwrap();
    assert_eq!(bits(&packet, 39, 8), 9);
    assert_eq!(bits(&packet, 47, 8), (4 << 5) | 4);
    let coefs: Vec<i16> = (0..4)
        .map(|k| bits(&packet, 55 + 16 * k, 16) as u16 as i16)
        .collect();
    assert_eq!(coefs, [1216, -928, -64, 0]);
}
