use super::timestamp::Timebase;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Codec {
    H264,
    Hevc,
    Mpeg2Video,
    Mpeg4Visual,
    H263,
    Vp8,
    Vp9,
    Av1,
    Aac,
    Mp3,
    Opus,
    Vorbis,
    Flac,
    Alac,
    Mp2,
    Ac3,
    Eac3,
    AmrNb,
    AmrWb,
    TimedText,
    Other(String),
}

impl Codec {
    pub fn name(&self) -> &str {
        match self {
            Self::H264 => "H.264",
            Self::Hevc => "HEVC",
            Self::Mpeg2Video => "MPEG-2 video",
            Self::Mpeg4Visual => "MPEG-4 Visual",
            Self::H263 => "H.263",
            Self::Vp8 => "VP8",
            Self::Vp9 => "VP9",
            Self::Av1 => "AV1",
            Self::Aac => "AAC",
            Self::Mp3 => "MP3",
            Self::Opus => "Opus",
            Self::Vorbis => "Vorbis",
            Self::Flac => "FLAC",
            Self::Alac => "ALAC",
            Self::AmrNb => "AMR-NB",
            Self::AmrWb => "AMR-WB",
            Self::TimedText => "3GPP timed text",
            Self::Mp2 => "MP2",
            Self::Ac3 => "AC-3",
            Self::Eac3 => "E-AC-3",
            Self::Other(name) => name,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FrameRate {
    Constant { num: u32, den: u32 },
    Variable { average: Option<(u32, u32)> },
}

impl FrameRate {
    pub fn is_variable(&self) -> bool {
        matches!(self, Self::Variable { .. })
    }

    pub fn fps(&self) -> Option<f64> {
        match *self {
            Self::Constant { num, den }
            | Self::Variable {
                average: Some((num, den)),
            } if den > 0 => Some(f64::from(num) / f64::from(den)),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rotation {
    None,
    Quarter,
    Half,
    ThreeQuarters,
}

impl Rotation {
    pub fn degrees(self) -> u16 {
        match self {
            Self::None => 0,
            Self::Quarter => 90,
            Self::Half => 180,
            Self::ThreeQuarters => 270,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ColorRange {
    #[default]
    Unspecified,
    Limited,
    Full,
}

impl ColorRange {
    pub fn name(self) -> &'static str {
        match self {
            Self::Unspecified => "unspecified",
            Self::Limited => "limited",
            Self::Full => "full",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
pub struct Hdr {
    pub pq: bool,
    pub hlg: bool,
    pub mastering_display: bool,
    pub content_light_level: bool,
    pub dolby_vision: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VideoParams {
    pub width: u32,
    pub height: u32,
    pub frame_rate: FrameRate,
    pub rotation: Rotation,
    pub color_range: ColorRange,
    pub primaries: u8,
    pub transfer: u8,
    pub matrix: u8,
    pub hdr: Hdr,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AudioParams {
    pub sample_rate: u32,
    pub channels: u16,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StreamDetail {
    Video(VideoParams),
    Audio(AudioParams),
    Subtitle,
    Data,
    Attachment,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StreamKind {
    Video,
    Audio,
    Subtitle,
    Data,
    Attachment,
}

impl StreamKind {
    pub fn name(self) -> &'static str {
        match self {
            Self::Video => "video",
            Self::Audio => "audio",
            Self::Subtitle => "subtitle",
            Self::Data => "data",
            Self::Attachment => "attachment",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EditSegment {
    pub media_time: i64,
    pub duration: u64,
    pub rate_num: i16,
    pub rate_den: i16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MasteringDisplay {
    pub primaries: [(u16, u16); 3],
    pub white_point: (u16, u16),
    pub max_luminance: u32,
    pub min_luminance: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct StreamConfig {
    pub codec_private: Vec<u8>,
    pub sample_entry: Option<[u8; 4]>,
    pub language: Option<String>,
    pub mastering_display: Option<MasteringDisplay>,
    pub light_level: Option<(u16, u16)>,
    pub dolby_vision: Option<Vec<u8>>,
    pub codec_delay_ns: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StreamInfo {
    pub codec: Codec,
    pub timebase: Timebase,
    pub bitrate_bps: Option<u64>,
    pub declared_packets: Option<u64>,
    pub edit_list: Vec<EditSegment>,
    pub detail: StreamDetail,
    pub config: StreamConfig,
}

impl StreamInfo {
    pub fn kind(&self) -> StreamKind {
        match self.detail {
            StreamDetail::Video(_) => StreamKind::Video,
            StreamDetail::Audio(_) => StreamKind::Audio,
            StreamDetail::Subtitle => StreamKind::Subtitle,
            StreamDetail::Data => StreamKind::Data,
            StreamDetail::Attachment => StreamKind::Attachment,
        }
    }

    pub fn video(&self) -> Option<&VideoParams> {
        match &self.detail {
            StreamDetail::Video(params) => Some(params),
            _ => None,
        }
    }

    pub fn audio(&self) -> Option<&AudioParams> {
        match &self.detail {
            StreamDetail::Audio(params) => Some(params),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Chapter {
    pub start_micros: u64,
    pub end_micros: u64,
    pub title: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ContainerInfo {
    pub container: String,
    pub streams: Vec<StreamInfo>,
    pub chapters: Vec<Chapter>,
    pub metadata: Vec<(String, String)>,
    pub duration_micros: Option<u64>,
    pub bitrate_bps: Option<u64>,
    pub declared_packets: Option<u64>,
    pub elements: u64,
    pub nesting_depth: u32,
    pub brand: Option<String>,
}
