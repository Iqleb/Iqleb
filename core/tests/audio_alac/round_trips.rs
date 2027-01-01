use iqleb_core::audio::{AlacStreamConfig, ALAC_BIT_DEPTHS};

use super::support::{config, decode_packets, encode_all, signal, Kind};

fn assert_exact(depth: u8, channels: u16, kind: Kind, frames: usize) {
    let samples = signal(kind, depth, usize::from(channels), frames);
    let (cookie, packets) = encode_all(config(channels, depth), &samples);
    assert_eq!(
        decode_packets(&cookie, &packets),
        samples,
        "{depth}-bit {channels}ch {kind:?} {frames} frames"
    );
}

#[test]
fn every_depth_layout_and_signal_decodes_back_exactly() {
    for depth in ALAC_BIT_DEPTHS {
        for channels in 1..=8 {
            for kind in Kind::ALL {
                assert_exact(depth, channels, kind, 4_500);
            }
        }
    }
}

#[test]
fn frame_counts_around_the_packet_boundaries_decode_back_exactly() {
    for frames in [
        1, 2, 7, 8, 9, 31, 32, 33, 255, 4_095, 4_096, 4_097, 8_192, 8_193,
    ] {
        for (depth, channels) in [(16, 1), (16, 2), (24, 2), (32, 3), (20, 6)] {
            assert_exact(depth, channels, Kind::Tone, frames);
            assert_exact(depth, channels, Kind::Noise, frames);
        }
    }
}

#[test]
fn full_scale_extremes_decode_back_exactly() {
    for depth in ALAC_BIT_DEPTHS {
        let low = -(1_i64 << (depth - 1)) as i32;
        let high = ((1_i64 << (depth - 1)) - 1) as i32;
        for channels in [1_u16, 2] {
            let pattern = [low, high, high, low, 0, low, low, high, 0, 0];
            let samples: Vec<i32> = (0..9_000).map(|at| pattern[at % pattern.len()]).collect();
            let config = AlacStreamConfig {
                sample_rate: 48_000,
                channels,
                bit_depth: depth,
            };
            let (cookie, packets) = encode_all(config, &samples);
            assert_eq!(
                decode_packets(&cookie, &packets),
                samples,
                "{depth} {channels}"
            );
        }
    }
}

#[test]
fn long_digital_silence_and_one_sample_runs_decode_back_exactly() {
    for depth in ALAC_BIT_DEPTHS {
        let mut samples = vec![0; 70_000];
        samples[69_999] = 1;
        samples[3] = -1;
        let config = AlacStreamConfig {
            sample_rate: 96_000,
            channels: 1,
            bit_depth: depth,
        };
        let (cookie, packets) = encode_all(config, &samples);
        assert_eq!(decode_packets(&cookie, &packets), samples, "{depth}");
    }
}
