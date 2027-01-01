use iqleb_core::audio::{AlacEncoder, AlacStreamConfig, FRAME_FRAMES};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Noise,
    Tone,
    Silence,
    Sparse,
    Extreme,
    Ramp,
}

impl Kind {
    pub const ALL: [Kind; 6] = [
        Kind::Noise,
        Kind::Tone,
        Kind::Silence,
        Kind::Sparse,
        Kind::Extreme,
        Kind::Ramp,
    ];
}

fn fit(value: i64, depth: u8) -> i32 {
    let top = (1_i64 << (depth - 1)) - 1;
    value.clamp(-top - 1, top) as i32
}

pub fn signal(kind: Kind, depth: u8, channels: usize, frames: usize) -> Vec<i32> {
    let top = (1_i64 << (depth - 1)) - 1;
    let mut state = 0x2545_F491_4F6C_DD1D_u64 ^ (u64::from(depth) << 32) ^ channels as u64;
    let mut next = move || {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        state >> 33
    };
    let mut samples = Vec::with_capacity(frames * channels);
    for frame in 0..frames {
        for channel in 0..channels {
            let value = match kind {
                Kind::Noise => (next() as i64 % (2 * top + 2)) - top - 1,
                Kind::Tone => {
                    let tone = ((frame as f64 * (0.01 + 0.003 * channel as f64)).sin()
                        * 0.6
                        * top as f64) as i64;
                    tone + (next() as i64 % 41) - 20
                }
                Kind::Silence => 0,
                Kind::Sparse if frame % 97 == 0 => (next() as i64 % 7) - 3,
                Kind::Sparse => 0,
                Kind::Extreme if (frame + channel) % 2 == 0 => top,
                Kind::Extreme => -top - 1,
                Kind::Ramp => ((frame as i64 * 37 + channel as i64 * 1000) % (2 * top + 1)) - top,
            };
            samples.push(fit(value, depth));
        }
    }
    samples
}

pub fn encode_all(config: AlacStreamConfig, samples: &[i32]) -> (Vec<u8>, Vec<Vec<u8>>) {
    let mut encoder = AlacEncoder::new(config).unwrap();
    let packets = samples
        .chunks(FRAME_FRAMES * usize::from(config.channels))
        .map(|chunk| encoder.encode_packet(chunk).unwrap())
        .collect();
    (encoder.cookie(), packets)
}

pub fn fnv(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3)
    })
}
