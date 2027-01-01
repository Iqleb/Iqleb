use iqleb_core::audio::ALAC_BIT_DEPTHS;

use super::support::{config, encode_all, fnv};

const CHANNELS: [usize; 3] = [1, 2, 6];
const FRAMES: usize = 9_000;

type AppleDigests = [[u64; 3]; 4];

fn random(state: &mut u64) -> i64 {
    *state = state
        .wrapping_mul(6_364_136_223_846_793_005)
        .wrapping_add(1_442_695_040_888_963_407);
    (*state >> 33) as i64
}

fn triangle(at: usize, peak: i64) -> i64 {
    let phase = (at % 1_009) as i64;
    let rise = if phase < 504 { phase } else { 1_009 - phase };
    2 * peak * rise / 504 - peak
}

fn assert_apple_bytes(expected: AppleDigests, sample: fn(usize, usize, i64, &mut u64) -> i64) {
    assert_eq!(ALAC_BIT_DEPTHS, [16, 20, 24, 32]);
    for (depth, row) in ALAC_BIT_DEPTHS.into_iter().zip(expected) {
        let top = (1_i64 << (depth - 1)) - 1;
        for (channels, digest) in CHANNELS.into_iter().zip(row) {
            let mut state = 0x2545_F491_4F6C_DD1D;
            let samples: Vec<i32> = (0..FRAMES * channels)
                .map(|at| sample(at / channels, at % channels, top, &mut state) as i32)
                .collect();
            let mut stream = Vec::new();
            for packet in encode_all(config(channels as u16, depth), &samples).1 {
                stream.extend((packet.len() as u32).to_be_bytes());
                stream.extend(packet);
            }
            assert_eq!(fnv(&stream), digest, "{depth}-bit, {channels} channels");
        }
    }
}

#[test]
fn a_wave_with_noise_encodes_to_the_bytes_of_apples_encoder() {
    let expected = [
        [
            0x3026_84e2_8a57_a652,
            0xf54f_772a_be66_0ac9,
            0x4d5e_4914_6c51_5f42,
        ],
        [
            0xa7cd_3101_e343_8e92,
            0x3852_afef_71e8_4b3c,
            0x8198_dbc0_b02f_d088,
        ],
        [
            0x495b_001c_35af_93b5,
            0x21c7_6864_3f45_41d6,
            0xa895_cbde_e481_c91e,
        ],
        [
            0xe982_52f5_016a_2250,
            0x7625_9ed0_fa1d_7a6c,
            0xaef7_fe83_8079_1608,
        ],
    ];
    assert_apple_bytes(expected, |frame, channel, top, state| {
        triangle(frame * (channel + 3), top / 2) + random(state) % 41 - 20
    });
}

#[test]
fn noise_encodes_to_the_bytes_of_apples_encoder() {
    let expected = [
        [
            0x0b98_b485_8e8b_63a7,
            0x4c13_81f4_8488_c3cf,
            0x1139_9424_212f_c893,
        ],
        [
            0xb5de_f280_cc4a_739b,
            0x281d_c433_5bfe_81e2,
            0x8042_172d_60c6_01de,
        ],
        [
            0x0863_e130_a17e_e38c,
            0x79b9_d6fe_1612_6966,
            0x348a_7c4a_fde7_ef10,
        ],
        [
            0xe151_0e31_2097_b853,
            0xd857_d6a4_c4f4_26b9,
            0x5ef7_0535_afe7_317f,
        ],
    ];
    assert_apple_bytes(expected, |_, _, top, state| {
        random(state) % (2 * top + 2) - top - 1
    });
}

#[test]
fn full_scale_steps_encode_to_the_bytes_of_apples_encoder() {
    let expected = [
        [
            0xa2e4_937d_16b9_e460,
            0xed22_0ffc_2cd3_1c53,
            0xa1ae_6d9c_3cee_c56f,
        ],
        [
            0x26f2_e1ca_ae37_ce06,
            0x1b1a_3944_e7a1_43e6,
            0xcd38_5ab4_5513_3a45,
        ],
        [
            0xdd6b_4dae_bfc5_f6e1,
            0xb199_a5b3_c8e5_eec5,
            0x1000_5b64_f747_4cd4,
        ],
        [
            0x003c_c397_3506_0976,
            0x8506_ec4a_fa13_b37f,
            0x7497_07ea_8e01_ef79,
        ],
    ];
    assert_apple_bytes(
        expected,
        |frame, _, top, _| if frame % 97 < 48 { top } else { -top - 1 },
    );
}

#[test]
fn sparse_clicks_encode_to_the_bytes_of_apples_encoder() {
    let expected = [
        [
            0x06f6_02d3_b90d_54d5,
            0xa357_9370_3090_6cfa,
            0xb517_0812_0916_7b16,
        ],
        [
            0x6439_a5d8_beb9_06eb,
            0xa48a_d25e_4db7_69a7,
            0x2b11_a437_0ded_04d2,
        ],
        [
            0x347f_80fa_e662_bc22,
            0xb491_8ead_c969_3632,
            0xf48f_e844_b25b_2d0f,
        ],
        [
            0x675e_388d_d824_75a2,
            0xa7e4_350b_974f_442d,
            0xb969_9bb0_84c9_c9cb,
        ],
    ];
    assert_apple_bytes(expected, |frame, _, _, state| {
        if frame % 97 == 0 {
            random(state) % 7 - 3
        } else {
            0
        }
    });
}
