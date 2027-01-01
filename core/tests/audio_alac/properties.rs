use iqleb_core::audio::FRAME_FRAMES;
use proptest::prelude::*;

use super::support::{config, decode_packets, encode_all, signal, Kind};

const CASES: u32 = 40;

fn case_budget() -> u32 {
    std::env::var("PROPTEST_CASES")
        .ok()
        .and_then(|raw| raw.trim().parse::<u32>().ok())
        .filter(|cases| *cases > 0)
        .unwrap_or(CASES)
}

fn depths() -> impl Strategy<Value = u8> {
    prop::sample::select(vec![16_u8, 20, 24, 32])
}

fn truncated(sample: i32, depth: u8) -> i32 {
    let unused = 32 - u32::from(depth);
    (sample << unused) >> unused
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(case_budget()))]

    #[test]
    fn arbitrary_sample_bits_decode_back_truncated_to_the_depth(
        depth in depths(),
        channels in 1_u16..=8,
        frames in 1_usize..700,
        seed in prop::collection::vec(any::<i32>(), 1..64),
    ) {
        let samples: Vec<i32> = (0..frames * usize::from(channels))
            .map(|at| seed[at % seed.len()].rotate_left((at % 31) as u32) ^ at as i32)
            .collect();
        let (cookie, packets) = encode_all(config(channels, depth), &samples);
        let expected: Vec<i32> = samples.iter().map(|s| truncated(*s, depth)).collect();
        prop_assert_eq!(decode_packets(&cookie, &packets), expected);
    }

    #[test]
    fn shaped_signals_of_any_length_decode_back_exactly(
        depth in depths(),
        channels in 1_u16..=8,
        frames in 1_usize..(FRAME_FRAMES * 2 + 300),
        kind in prop::sample::select(Kind::ALL.to_vec()),
    ) {
        let samples = signal(kind, depth, usize::from(channels), frames);
        let (cookie, packets) = encode_all(config(channels, depth), &samples);
        prop_assert_eq!(packets.len(), frames.div_ceil(FRAME_FRAMES));
        prop_assert_eq!(decode_packets(&cookie, &packets), samples);
    }

    #[test]
    fn packets_stay_within_the_reference_bound(
        depth in depths(),
        channels in 1_u16..=8,
        frames in 1_usize..FRAME_FRAMES,
        seed in any::<i32>(),
    ) {
        let samples: Vec<i32> = (0..frames * usize::from(channels))
            .map(|at| seed.wrapping_mul(at as i32 | 1).rotate_left((at % 29) as u32))
            .collect();
        let (_, packets) = encode_all(config(channels, depth), &samples);
        let bound = FRAME_FRAMES * usize::from(channels) * ((10 + 32) / 8) + 1;
        prop_assert!(packets.iter().all(|packet| packet.len() <= bound));
    }
}
