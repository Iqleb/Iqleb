use super::super::codec_config::aac_config_for_legacy_id;
use super::super::stream::Codec;

const ALAC_ATOM: &[u8] = b"\0\0\0\x24alac\0\0\0\0";
const ALAC_CONFIG_BYTES: usize = 24;

fn alac_config(private: Vec<u8>) -> Vec<u8> {
    private
        .windows(ALAC_ATOM.len() + ALAC_CONFIG_BYTES)
        .find_map(|part| part.strip_prefix(ALAC_ATOM))
        .map_or_else(|| private.clone(), <[u8]>::to_vec)
}

pub(super) fn codec_from_id(
    id: &str,
    private: Vec<u8>,
    rate: u32,
    channels: u16,
) -> (Codec, Vec<u8>) {
    let codec = match id {
        "V_MPEG4/ISO/AVC" => Codec::H264,
        "V_MPEGH/ISO/HEVC" => Codec::Hevc,
        "V_AV1" => Codec::Av1,
        "V_VP8" => Codec::Vp8,
        "V_VP9" => return (Codec::Vp9, Vec::new()),
        "V_MPEG2" => Codec::Mpeg2Video,
        "V_MPEG4/ISO/SP" | "V_MPEG4/ISO/ASP" | "V_MPEG4/ISO/AP" => Codec::Mpeg4Visual,
        "A_AAC" => Codec::Aac,
        "A_MPEG/L3" => Codec::Mp3,
        "A_MPEG/L2" => Codec::Mp2,
        "A_AC3" => Codec::Ac3,
        "A_EAC3" => Codec::Eac3,
        "A_OPUS" => Codec::Opus,
        "A_VORBIS" => Codec::Vorbis,
        "A_FLAC" => Codec::Flac,
        "A_ALAC" => return (Codec::Alac, alac_config(private)),
        legacy if legacy.starts_with("A_AAC/") => {
            let profile = legacy.rsplit('/').next().unwrap_or_default();
            let config = if private.is_empty() {
                aac_config_for_legacy_id(profile, rate, channels).unwrap_or_default()
            } else {
                private
            };
            return (Codec::Aac, config);
        }
        other => Codec::Other(other.to_string()),
    };
    (codec, private)
}

pub(super) fn id_for(codec: &Codec) -> Option<&'static str> {
    Some(match codec {
        Codec::H264 => "V_MPEG4/ISO/AVC",
        Codec::Hevc => "V_MPEGH/ISO/HEVC",
        Codec::Av1 => "V_AV1",
        Codec::Vp8 => "V_VP8",
        Codec::Vp9 => "V_VP9",
        Codec::Mpeg2Video => "V_MPEG2",
        Codec::Mpeg4Visual => "V_MPEG4/ISO/ASP",
        Codec::Aac => "A_AAC",
        Codec::Mp3 => "A_MPEG/L3",
        Codec::Mp2 => "A_MPEG/L2",
        Codec::Ac3 => "A_AC3",
        Codec::Eac3 => "A_EAC3",
        Codec::Opus => "A_OPUS",
        Codec::Vorbis => "A_VORBIS",
        Codec::Flac => "A_FLAC",
        Codec::Alac => "A_ALAC",
        Codec::H263 | Codec::AmrNb | Codec::AmrWb | Codec::TimedText | Codec::Other(_) => {
            return None
        }
    })
}
