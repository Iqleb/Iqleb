use super::stream::{Codec, ColorRange, StreamInfo, VideoParams};
use super::timestamp::{rescale, Timebase};

#[cfg(test)]
mod tests;

const OPUS_MAGIC: &[u8; 8] = b"OpusHead";
const FLAC_MAGIC: &[u8; 4] = b"fLaC";

pub fn opus_head_from_dops(dops: &[u8]) -> Option<Vec<u8>> {
    if dops.len() < 11 {
        return None;
    }
    let mut head = OPUS_MAGIC.to_vec();
    head.extend_from_slice(&[1, dops[1]]);
    head.extend_from_slice(&u16::from_be_bytes([dops[2], dops[3]]).to_le_bytes());
    head.extend_from_slice(&u32::from_be_bytes([dops[4], dops[5], dops[6], dops[7]]).to_le_bytes());
    head.extend_from_slice(&i16::from_be_bytes([dops[8], dops[9]]).to_le_bytes());
    head.extend_from_slice(&dops[10..]);
    Some(head)
}

pub fn dops_from_opus_head(head: &[u8]) -> Option<Vec<u8>> {
    if head.len() < 19 || !head.starts_with(OPUS_MAGIC) {
        return None;
    }
    let mut dops = vec![0, head[9]];
    dops.extend_from_slice(&u16::from_le_bytes([head[10], head[11]]).to_be_bytes());
    dops.extend_from_slice(
        &u32::from_le_bytes([head[12], head[13], head[14], head[15]]).to_be_bytes(),
    );
    dops.extend_from_slice(&i16::from_le_bytes([head[16], head[17]]).to_be_bytes());
    dops.extend_from_slice(&head[18..]);
    Some(dops)
}

pub fn opus_pre_skip(head: &[u8]) -> Option<u16> {
    (head.len() >= 12 && head.starts_with(OPUS_MAGIC))
        .then(|| u16::from_le_bytes([head[10], head[11]]))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AlacTiming {
    pub sample_rate: u32,
    frame_length: u32,
}

impl AlacTiming {
    pub fn new(config: &[u8]) -> Option<Self> {
        let config: &[u8; 24] = config
            .first_chunk()
            .filter(|_| matches!(config.len(), 24 | 48))?;
        let word = |at: usize| u32::from_be_bytes([0, 1, 2, 3].map(|byte| config[at + byte]));
        let timing = Self {
            frame_length: word(0),
            sample_rate: word(20),
        };
        (timing.frame_length > 0 && timing.sample_rate > 0).then_some(timing)
    }

    pub fn packet_samples(&self, packet: &[u8]) -> u32 {
        let mut bits = Bits {
            data: packet,
            pos: 0,
        };
        let mut stated = || {
            let is_sound = matches!(bits.take(3)?, 0 | 1 | 3);
            bits.take(16)?;
            let is_partial = bits.take(1)? == 1;
            bits.take(3)?;
            if is_sound && is_partial {
                bits.take(32)
            } else {
                None
            }
        };
        stated().map_or(self.frame_length, |samples| samples.min(self.frame_length))
    }
}

pub fn flac_from_dfla(blocks: &[u8]) -> Vec<u8> {
    let mut out = FLAC_MAGIC.to_vec();
    out.extend_from_slice(blocks);
    out
}

pub fn dfla_from_flac(private: &[u8]) -> Option<&[u8]> {
    private.strip_prefix(FLAC_MAGIC.as_slice())
}

struct Bits<'a> {
    data: &'a [u8],
    pos: usize,
}

impl Bits<'_> {
    fn take(&mut self, count: usize) -> Option<u32> {
        let mut value = 0;
        for _ in 0..count {
            let byte = *self.data.get(self.pos / 8)?;
            value = (value << 1) | u32::from((byte >> (7 - self.pos % 8)) & 1);
            self.pos += 1;
        }
        Some(value)
    }
}

pub struct Vp9Header {
    pub profile: u8,
    pub bit_depth: u8,
    pub subsampling: u8,
    pub full_range: bool,
}

pub fn vp9_keyframe_header(frame: &[u8]) -> Option<Vp9Header> {
    let mut bits = Bits {
        data: frame,
        pos: 0,
    };
    if bits.take(2)? != 2 {
        return None;
    }
    let low = bits.take(1)?;
    let profile = (bits.take(1)? << 1 | low) as u8;
    if profile == 3 {
        bits.take(1)?;
    }
    if bits.take(1)? == 1 || bits.take(1)? != 0 {
        return None;
    }
    bits.take(2)?;
    if bits.take(24)? != 0x49_83_42 {
        return None;
    }
    let bit_depth = if profile >= 2 {
        if bits.take(1)? == 1 {
            12
        } else {
            10
        }
    } else {
        8
    };
    let color_space = bits.take(3)?;
    let (full_range, subsampling) = if color_space == 7 {
        (true, 3)
    } else {
        let full = bits.take(1)? == 1;
        let subsampling = if profile == 1 || profile == 3 {
            match (bits.take(1)?, bits.take(1)?) {
                (1, 0) => 2,
                (0, 0) => 3,
                _ => 1,
            }
        } else {
            1
        };
        (full, subsampling)
    };
    Some(Vp9Header {
        profile,
        bit_depth,
        subsampling,
        full_range,
    })
}

fn vp9_level(width: u32, height: u32, fps: f64) -> u8 {
    const LEVELS: [(u8, u64, u64); 14] = [
        (10, 36_864, 829_440),
        (11, 73_728, 2_764_800),
        (20, 122_880, 4_608_000),
        (21, 245_760, 9_216_000),
        (30, 552_960, 20_736_000),
        (31, 983_040, 36_864_000),
        (40, 2_228_224, 83_558_400),
        (41, 2_228_224, 160_432_128),
        (50, 8_912_896, 311_951_360),
        (51, 8_912_896, 588_251_136),
        (52, 8_912_896, 1_176_502_272),
        (60, 35_651_584, 1_176_502_272),
        (61, 35_651_584, 2_353_004_544),
        (62, 35_651_584, 4_706_009_088),
    ];
    let picture = u64::from(width) * u64::from(height);
    let rate = (picture as f64 * fps) as u64;
    LEVELS
        .iter()
        .find(|(_, size, samples)| picture <= *size && rate <= *samples)
        .map_or(62, |(level, _, _)| *level)
}

pub fn vpcc_from_keyframe(frame: &[u8], video: &VideoParams) -> Option<Vec<u8>> {
    let header = vp9_keyframe_header(frame)?;
    let full_range = match video.color_range {
        ColorRange::Full => true,
        ColorRange::Limited => false,
        ColorRange::Unspecified => header.full_range,
    };
    let level = vp9_level(
        video.width,
        video.height,
        video.frame_rate.fps().unwrap_or(30.0),
    );
    let code = |value: u8| if value == 0 { 2 } else { value };
    Some(vec![
        1,
        0,
        0,
        0,
        header.profile,
        level,
        header.bit_depth << 4 | header.subsampling << 1 | u8::from(full_range),
        code(video.primaries),
        code(video.transfer),
        if header.subsampling == 3 {
            video.matrix
        } else {
            code(video.matrix)
        },
        0,
        0,
    ])
}

pub fn colour_from_vpcc(vpcc: &[u8]) -> Option<(u8, u8, u8, Option<bool>)> {
    let &[1, _, _, _, _, _, format, primaries, transfer, matrix, ..] = vpcc else {
        return None;
    };
    let full_range = format & 1 == 1;
    let named = full_range || [primaries, transfer, matrix] != [2; 3];
    named.then_some((primaries, transfer, matrix, Some(full_range)))
}

pub fn aac_config_for_legacy_id(profile: &str, sample_rate: u32, channels: u16) -> Option<Vec<u8>> {
    let object = match profile {
        "MAIN" => 1,
        "LC" => 2,
        "SSR" => 3,
        "LTP" => 4,
        _ => return None,
    };
    const RATES: [u32; 13] = [
        96_000, 88_200, 64_000, 48_000, 44_100, 32_000, 24_000, 22_050, 16_000, 12_000, 11_025,
        8_000, 7_350,
    ];
    let index = RATES.iter().position(|rate| *rate == sample_rate)? as u16;
    let bits: u16 = (object << 11) | (index << 7) | ((channels & 0xF) << 3);
    Some(bits.to_be_bytes().to_vec())
}

pub fn codec_delay_ns(stream: &StreamInfo) -> u64 {
    if let Some(ns) = stream.config.codec_delay_ns {
        return ns;
    }
    match (&stream.codec, opus_pre_skip(&stream.config.codec_private)) {
        (Codec::Opus, Some(pre_skip)) => u64::from(pre_skip) * 1_000_000_000 / 48_000,
        _ => 0,
    }
}

pub fn codec_delay(stream: &StreamInfo) -> i64 {
    if let Some(ns) = stream.config.codec_delay_ns {
        return rescale(
            i64::try_from(ns).unwrap_or(i64::MAX),
            Timebase {
                num: 1,
                den: 1_000_000_000,
            },
            stream.timebase,
        );
    }
    match (&stream.codec, opus_pre_skip(&stream.config.codec_private)) {
        (Codec::Opus, Some(pre_skip)) => rescale(
            i64::from(pre_skip),
            Timebase {
                num: 1,
                den: 48_000,
            },
            stream.timebase,
        ),
        _ => 0,
    }
}
