use super::flac::FlacLevel;
use super::metadata::TagContainer;
use super::pcm::{SampleFormat, MAX_SAMPLE_RATE, MIN_SAMPLE_RATE};
use super::stream::CodecInfo;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QualityPreset {
    Small,
    Balanced,
    High,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Quality {
    Preset(QualityPreset),
    Bitrate(u32),
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum AuEncoding {
    #[default]
    Pcm,
    MuLaw,
    ALaw,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct AudioOptions {
    pub quality: Option<Quality>,
    pub sample_rate: Option<u32>,
    pub channels: Option<u16>,
    pub fail_on_loss: bool,
    pub flac_level: Option<FlacLevel>,
    pub au_encoding: Option<AuEncoding>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SampleRates {
    Between(u32, u32),
    OneOf(&'static [u32]),
}

impl SampleRates {
    pub const ANY: Self = Self::Between(MIN_SAMPLE_RATE, MAX_SAMPLE_RATE);

    pub fn holds(self, rate: u32) -> bool {
        match self {
            Self::Between(min, max) => (min..=max).contains(&rate),
            Self::OneOf(rates) => rates.contains(&rate),
        }
    }

    pub fn nearest(self, rate: u32) -> u32 {
        match self {
            Self::Between(min, max) => rate.clamp(min, max),
            Self::OneOf(rates) => rates
                .iter()
                .copied()
                .filter(|held| *held >= rate)
                .min()
                .or_else(|| rates.iter().copied().max())
                .unwrap_or(rate),
        }
    }

    pub fn describe(self) -> String {
        match self {
            Self::Between(min, max) => format!("{min} to {max} Hz"),
            Self::OneOf(rates) => {
                let listed: Vec<_> = rates.iter().map(u32::to_string).collect();
                format!("{} Hz", listed.join(", "))
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct QualitySupport {
    pub presets: bool,
    pub bitrate_kbps: Option<(u32, u32)>,
}

impl QualitySupport {
    pub const NONE: Self = Self {
        presets: false,
        bitrate_kbps: None,
    };
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EncoderCaps {
    pub codec: CodecInfo,
    pub sample_rates: SampleRates,
    pub max_channels: u16,
    pub formats: &'static [SampleFormat],
    pub quality: QualitySupport,
    pub tags: TagContainer,
}
