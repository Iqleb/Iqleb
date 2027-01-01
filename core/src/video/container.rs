use iqleb_formats::Maturity;

use super::stream::Codec;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Container {
    Mp4,
    Mov,
    Mkv,
    WebM,
    ThreeGp,
    ThreeG2,
    M4v,
    Avi,
    Asf,
    MpegTs,
    MpegPs,
    Flv,
    Ogv,
}

const MP4_CARRIES: &[Codec] = &[
    Codec::H264,
    Codec::Hevc,
    Codec::Mpeg2Video,
    Codec::Mpeg4Visual,
    Codec::H263,
    Codec::Vp9,
    Codec::Av1,
    Codec::Aac,
    Codec::Mp3,
    Codec::Opus,
    Codec::Flac,
    Codec::Alac,
    Codec::AmrNb,
    Codec::AmrWb,
    Codec::Mp2,
    Codec::Ac3,
    Codec::Eac3,
];
const MOV_CARRIES: &[Codec] = &[
    Codec::H264,
    Codec::Hevc,
    Codec::Mpeg4Visual,
    Codec::H263,
    Codec::Aac,
    Codec::Mp3,
    Codec::Alac,
    Codec::AmrNb,
    Codec::AmrWb,
];
const THREEGPP_CARRIES: &[Codec] = &[
    Codec::H263,
    Codec::Mpeg4Visual,
    Codec::H264,
    Codec::Aac,
    Codec::AmrNb,
    Codec::AmrWb,
];
const MKV_CARRIES: &[Codec] = &[
    Codec::H264,
    Codec::Hevc,
    Codec::Mpeg2Video,
    Codec::Mpeg4Visual,
    Codec::Vp8,
    Codec::Vp9,
    Codec::Av1,
    Codec::Aac,
    Codec::Mp3,
    Codec::Opus,
    Codec::Vorbis,
    Codec::Flac,
    Codec::Alac,
    Codec::Mp2,
    Codec::Ac3,
    Codec::Eac3,
];
const MPEG_CARRIES: &[Codec] = &[
    Codec::H264,
    Codec::Hevc,
    Codec::Mpeg2Video,
    Codec::Aac,
    Codec::Mp3,
    Codec::Mp2,
    Codec::Ac3,
    Codec::Eac3,
];
const WEBM_CARRIES: &[Codec] = &[
    Codec::Vp8,
    Codec::Vp9,
    Codec::Av1,
    Codec::Vorbis,
    Codec::Opus,
];

impl Container {
    pub fn for_output(format: crate::format::OutputFormat) -> Option<Self> {
        use crate::format::OutputFormat;
        match format {
            OutputFormat::Mp4 => Some(Self::Mp4),
            OutputFormat::Mov => Some(Self::Mov),
            OutputFormat::Mkv => Some(Self::Mkv),
            OutputFormat::Webm => Some(Self::WebM),
            OutputFormat::ThreeGp => Some(Self::ThreeGp),
            OutputFormat::ThreeG2 => Some(Self::ThreeG2),
            OutputFormat::M4v => Some(Self::M4v),
            _ => None,
        }
    }

    pub const ALL: [Container; 13] = [
        Container::Mp4,
        Container::Mov,
        Container::Mkv,
        Container::WebM,
        Container::ThreeGp,
        Container::ThreeG2,
        Container::M4v,
        Container::Avi,
        Container::Asf,
        Container::MpegTs,
        Container::MpegPs,
        Container::Flv,
        Container::Ogv,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Mp4 => "mp4",
            Self::Mov => "mov",
            Self::Mkv => "mkv",
            Self::WebM => "webm",
            Self::ThreeGp => "3gp",
            Self::ThreeG2 => "3g2",
            Self::M4v => "m4v",
            Self::Avi => "avi",
            Self::Asf => "asf",
            Self::MpegTs => "mpeg-ts",
            Self::MpegPs => "mpeg-ps",
            Self::Flv => "flv",
            Self::Ogv => "ogv",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Mp4 => "MP4",
            Self::Mov => "MOV",
            Self::Mkv => "MKV",
            Self::WebM => "WebM",
            Self::ThreeGp => "3GP",
            Self::ThreeG2 => "3G2",
            Self::M4v => "M4V",
            Self::Avi => "AVI",
            Self::Asf => "ASF or WMV",
            Self::MpegTs => "MPEG-TS",
            Self::MpegPs => "MPEG-PS",
            Self::Flv => "FLV",
            Self::Ogv => "OGV",
        }
    }

    pub fn parse(name: &str) -> Option<Self> {
        let name = name.to_ascii_lowercase();
        Some(match name.as_str() {
            "mp4" => Self::Mp4,
            "3gp" => Self::ThreeGp,
            "3g2" => Self::ThreeG2,
            "m4v" => Self::M4v,
            "mov" | "quicktime" => Self::Mov,
            "mkv" | "matroska" => Self::Mkv,
            "webm" => Self::WebM,
            "avi" => Self::Avi,
            "asf" | "wmv" | "asf or wmv" => Self::Asf,
            "mpeg-ts" | "mpegts" | "ts" | "mts" | "m2ts" => Self::MpegTs,
            "mpeg-ps" | "mpegps" | "mpg" | "mpeg" | "vob" => Self::MpegPs,
            "flv" => Self::Flv,
            "ogv" => Self::Ogv,
            _ => return None,
        })
    }

    pub fn tier(self) -> Option<Maturity> {
        match self {
            Self::Mp4
            | Self::Mov
            | Self::Mkv
            | Self::WebM
            | Self::ThreeGp
            | Self::ThreeG2
            | Self::M4v
            | Self::MpegTs
            | Self::MpegPs => Some(Maturity::Beta),
            _ => None,
        }
    }

    pub fn reads(self) -> bool {
        self.tier().is_some()
    }

    pub fn writes(self) -> bool {
        matches!(
            self,
            Self::Mp4
                | Self::Mov
                | Self::Mkv
                | Self::WebM
                | Self::ThreeGp
                | Self::ThreeG2
                | Self::M4v
        )
    }

    pub fn reason_unsupported(self) -> &'static str {
        match self {
            Self::Avi => "no qualifying demuxer exists",
            Self::MpegTs | Self::MpegPs => "it is offered as an input only",
            Self::Asf => {
                "Microsoft's ASF and WMV formats are proprietary and no qualifying engine exists"
            }
            Self::Flv => "its specification licence has not been confirmed",
            Self::Ogv => "it needs Theora video, and no engine qualifies",
            Self::Mp4
            | Self::Mov
            | Self::Mkv
            | Self::WebM
            | Self::ThreeGp
            | Self::ThreeG2
            | Self::M4v => "",
        }
    }

    pub fn carried(self) -> &'static [Codec] {
        match self {
            Self::Mp4 | Self::M4v => MP4_CARRIES,
            Self::ThreeGp | Self::ThreeG2 => THREEGPP_CARRIES,
            Self::Mov => MOV_CARRIES,
            Self::WebM => WEBM_CARRIES,
            Self::Mkv => MKV_CARRIES,
            Self::MpegTs | Self::MpegPs => MPEG_CARRIES,
            _ => &[],
        }
    }

    pub fn carries(self, codec: &Codec) -> bool {
        self.carried().contains(codec)
    }

    pub fn carries_chapters(self) -> bool {
        self.writes()
    }

    pub(in crate::video) fn chapter_limit(self) -> usize {
        match self {
            Self::Mp4 | Self::Mov | Self::ThreeGp | Self::ThreeG2 | Self::M4v => 255,
            _ => usize::MAX,
        }
    }

    pub fn carries_timed_text(self) -> bool {
        matches!(
            self,
            Self::Mp4 | Self::Mov | Self::ThreeGp | Self::ThreeG2 | Self::M4v
        )
    }

    pub fn from_brand(brand: Option<[u8; 4]>) -> Self {
        match brand {
            None | Some([b'q', b't', b' ', b' ']) => Self::Mov,
            Some([b'3', b'g', b'2', _]) => Self::ThreeG2,
            Some([b'3', b'g', _, _]) => Self::ThreeGp,
            Some([b'M', b'4', b'V', _]) => Self::M4v,
            Some(_) => Self::Mp4,
        }
    }
}
