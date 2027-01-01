use std::fmt;

use thiserror::Error;

use crate::read::dimensions::group_digits;
use crate::read::guard::human_bytes;
use crate::IqlebError;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    SampleRate {
        path: String,
        rate: u32,
    },
    Duration {
        path: String,
        seconds: u64,
        limit_seconds: u64,
    },
    TotalSamples {
        path: String,
        samples: u64,
        limit: u64,
    },
    Channels {
        path: String,
        channels: u16,
        limit: u16,
    },
    TagBytes {
        path: String,
        bytes: usize,
        limit: usize,
    },
    ArtBytes {
        path: String,
        bytes: usize,
        limit: usize,
    },
    OutputBytes {
        path: String,
        bytes: u64,
        limit: u64,
    },
    Memory {
        path: String,
        bytes: usize,
        budget: usize,
    },
    QualityUnsupported {
        output: String,
        codec: &'static str,
        setting: &'static str,
    },
    BitrateRange {
        output: String,
        kbps: u32,
        min: u32,
        max: u32,
    },
    TargetSampleRate {
        output: String,
        codec: &'static str,
        rate: u32,
        held: String,
    },
    TargetChannels {
        output: String,
        codec: &'static str,
        from: u16,
        to: u16,
    },
    FidelityLoss {
        output: String,
        kinds: String,
    },
}

impl Refusal {
    pub fn kind(&self) -> &'static str {
        match self {
            Self::SampleRate { .. } => "audio-sample-rate",
            Self::Duration { .. } => "audio-duration-limit",
            Self::TotalSamples { .. } => "audio-sample-limit",
            Self::Channels { .. } => "audio-channel-limit",
            Self::TagBytes { .. } => "audio-tag-limit",
            Self::ArtBytes { .. } => "audio-art-limit",
            Self::OutputBytes { .. } => "audio-output-limit",
            Self::Memory { .. } => "audio-needs-memory",
            Self::QualityUnsupported { .. } => "audio-quality-unsupported",
            Self::BitrateRange { .. } => "audio-bitrate-range",
            Self::TargetSampleRate { .. } => "audio-target-sample-rate",
            Self::TargetChannels { .. } => "audio-target-channels",
            Self::FidelityLoss { .. } => "audio-fidelity-loss",
        }
    }
}

impl Refusal {
    pub fn params(&self) -> Vec<(&'static str, String)> {
        let text = |name, value: &str| (name, value.to_owned());
        let number = |name, value: u64| (name, value.to_string());
        let size = |name, value: u64| (name, human_bytes(value));
        match self {
            Self::SampleRate { path, rate } => vec![
                text("path", path),
                number("rate", u64::from(*rate)),
                number("min", u64::from(super::pcm::MIN_SAMPLE_RATE)),
                number("max", u64::from(super::pcm::MAX_SAMPLE_RATE)),
            ],
            Self::Duration {
                path,
                seconds,
                limit_seconds,
            } => vec![
                text("path", path),
                text("duration", &length(*seconds)),
                text("limit", &length(*limit_seconds)),
            ],
            Self::TotalSamples {
                path,
                samples,
                limit,
            } => vec![
                text("path", path),
                number("samples", *samples),
                number("limit", *limit),
            ],
            Self::Channels {
                path,
                channels,
                limit,
            } => vec![
                text("path", path),
                number("channels", u64::from(*channels)),
                number("limit", u64::from(*limit)),
            ],
            Self::TagBytes { path, bytes, limit } | Self::ArtBytes { path, bytes, limit } => vec![
                text("path", path),
                size("size", *bytes as u64),
                size("limit", *limit as u64),
            ],
            Self::OutputBytes { path, bytes, limit } => vec![
                text("path", path),
                size("size", *bytes),
                size("limit", *limit),
            ],
            Self::Memory {
                path,
                bytes,
                budget,
            } => vec![
                text("path", path),
                size("size", *bytes as u64),
                size("limit", *budget as u64),
            ],
            Self::QualityUnsupported {
                output,
                codec,
                setting,
            } => vec![
                text("output", output),
                text("codec", codec),
                text("setting", setting),
            ],
            Self::BitrateRange {
                output,
                kbps,
                min,
                max,
            } => vec![
                text("output", output),
                number("kbps", u64::from(*kbps)),
                number("min", u64::from(*min)),
                number("max", u64::from(*max)),
            ],
            Self::TargetSampleRate {
                output,
                codec,
                rate,
                held,
            } => vec![
                text("output", output),
                text("codec", codec),
                number("rate", u64::from(*rate)),
                text("held", held),
            ],
            Self::TargetChannels {
                output,
                codec,
                from,
                to,
            } => vec![
                text("output", output),
                text("codec", codec),
                number("from", u64::from(*from)),
                number("to", u64::from(*to)),
            ],
            Self::FidelityLoss { output, kinds } => {
                vec![text("output", output), text("kinds", kinds)]
            }
        }
    }
}

pub(crate) fn length(seconds: u64) -> String {
    match seconds {
        3600.. => format!("{} h {} min", seconds / 3600, seconds % 3600 / 60),
        60.. => format!("{} min {} s", seconds / 60, seconds % 60),
        _ => format!("{seconds} s"),
    }
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::SampleRate { path, rate } => write!(
                f,
                "'{path}' declares a sample rate of {} Hz, outside the {} to {} Hz Iqleb converts.",
                group_digits(u64::from(*rate)),
                group_digits(u64::from(super::pcm::MIN_SAMPLE_RATE)),
                group_digits(u64::from(super::pcm::MAX_SAMPLE_RATE)),
            ),
            Self::Duration {
                path,
                seconds,
                limit_seconds,
            } => write!(
                f,
                "'{path}' runs {}, longer than the {} Iqleb converts in one file. Convert a shorter recording instead.",
                length(*seconds),
                length(*limit_seconds)
            ),
            Self::TotalSamples {
                path,
                samples,
                limit,
            } => write!(
                f,
                "'{path}' holds {} samples (frames times channels), above the {} limit. Convert a shorter or lower-rate recording instead.",
                group_digits(*samples),
                group_digits(*limit)
            ),
            Self::Channels {
                path,
                channels,
                limit,
            } => write!(
                f,
                "'{path}' has {channels} channels, above the {limit} Iqleb converts."
            ),
            Self::TagBytes { path, bytes, limit } => write!(
                f,
                "'{path}' carries {} of tag text, above the {} limit.",
                human_bytes(*bytes as u64),
                human_bytes(*limit as u64)
            ),
            Self::ArtBytes { path, bytes, limit } => write!(
                f,
                "'{path}' embeds {} of cover art, above the {} limit.",
                human_bytes(*bytes as u64),
                human_bytes(*limit as u64)
            ),
            Self::OutputBytes { path, bytes, limit } => write!(
                f,
                "Converting '{path}' would write about {}, above the {} one output may hold. Convert a shorter recording instead.",
                human_bytes(*bytes),
                human_bytes(*limit)
            ),
            Self::Memory {
                path,
                bytes,
                budget,
            } => write!(
                f,
                "Converting '{path}' needs about {} of working memory, above the {} this run may use. Free memory or raise IQLEB_MEMORY_BUDGET_MB, then try again.",
                human_bytes(*bytes as u64),
                human_bytes(*budget as u64)
            ),
            Self::QualityUnsupported {
                output,
                codec,
                setting,
            } => write!(
                f,
                "Cannot write '{output}': {codec} has no {setting} setting. Remove it, or choose a codec that has one."
            ),
            Self::BitrateRange {
                output,
                kbps,
                min,
                max,
            } => write!(
                f,
                "Cannot write '{output}': a bitrate of {kbps} kbps is outside the {min} to {max} kbps its codec accepts."
            ),
            Self::TargetSampleRate {
                output,
                codec,
                rate,
                held,
            } => write!(
                f,
                "Cannot write '{output}': {codec} cannot hold {} Hz; it holds {held}.",
                group_digits(u64::from(*rate))
            ),
            Self::TargetChannels {
                output,
                codec,
                from,
                to,
            } => write!(
                f,
                "Cannot write '{output}': Iqleb cannot turn {from} channels into {to}, or {codec} cannot hold {to}. Mono and stereo convert into each other; keep other channel counts as they are."
            ),
            Self::FidelityLoss { output, kinds } => write!(
                f,
                "Refusing to write '{output}': the conversion would lose fidelity ({kinds}). Nothing was written to that path."
            ),
        }
    }
}

impl std::error::Error for Refusal {}

#[derive(Debug, Error)]
pub enum AudioError {
    #[error("{0}")]
    Refused(#[from] Refusal),
    #[error(transparent)]
    Engine(#[from] IqlebError),
}

impl AudioError {
    pub fn kind(&self) -> &'static str {
        match self {
            Self::Refused(refusal) => refusal.kind(),
            Self::Engine(error) => error.kind(),
        }
    }
}

#[derive(Debug, Error)]
pub enum CodecError {
    #[error("{0}")]
    Damaged(String),
    #[error("{0}")]
    Unsupported(String),
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error("{0}")]
    Refused(Refusal),
}

impl From<AudioError> for IqlebError {
    fn from(error: AudioError) -> Self {
        match error {
            AudioError::Engine(error) => error,
            AudioError::Refused(Refusal::FidelityLoss { output, kinds }) => {
                let kinds = kinds
                    .split(", ")
                    .map(|code| {
                        super::notes::note_kind_code(code).unwrap_or_else(|| code.to_string())
                    })
                    .collect::<Vec<_>>()
                    .join(", ");
                IqlebError::FidelityLoss {
                    output,
                    kinds,
                    advice: String::new(),
                }
            }
            AudioError::Refused(refusal) => IqlebError::AudioRefused {
                refusal: refusal.kind(),
                message: refusal.to_string(),
                params: refusal.params(),
            },
        }
    }
}
