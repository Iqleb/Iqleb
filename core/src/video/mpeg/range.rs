use super::super::codec_config::colour_from_vpcc;
use super::super::stream::Codec;
use super::annexb::{parse_avc_sps, parse_hevc_sps};

const HEVC_SPS_ARRAY: u8 = 33;

pub(in crate::video) fn full_range(codec: &Codec, config: &[u8]) -> bool {
    match codec {
        Codec::H264 => avc_range(config),
        Codec::Hevc => hevc_range(config),
        Codec::Vp9 => colour_from_vpcc(config).and_then(|(_, _, _, full)| full),
        _ => None,
    }
    .unwrap_or(false)
}

fn avc_range(avcc: &[u8]) -> Option<bool> {
    let (sps, _) = prefixed(avcc.get(6..)?)?;
    parse_avc_sps(sps)?.picture.full_range
}

fn hevc_range(hvcc: &[u8]) -> Option<bool> {
    let mut rest = hvcc.get(23..)?;
    loop {
        let kind = rest.first()? & 0x3F;
        let count = u16::from_be_bytes([*rest.get(1)?, *rest.get(2)?]);
        rest = &rest[3..];
        for _ in 0..count {
            let (nal, after) = prefixed(rest)?;
            if kind == HEVC_SPS_ARRAY {
                return parse_hevc_sps(nal)?.picture.full_range;
            }
            rest = after;
        }
    }
}

fn prefixed(bytes: &[u8]) -> Option<(&[u8], &[u8])> {
    let (length, rest) = bytes.split_first_chunk::<2>()?;
    rest.split_at_checked(usize::from(u16::from_be_bytes(*length)))
}
