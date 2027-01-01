use std::fmt;

use thiserror::Error;

use super::container::Container;
use crate::audio::length;
use crate::note::NoteKind;
use crate::read::dimensions::group_digits;
use crate::read::guard::human_bytes;
use crate::IqlebError;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimestampFault {
    Missing,
    Backwards,
    PresentedBeforeDecoded,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    Duration {
        path: String,
        seconds: u64,
        limit_seconds: u64,
    },
    Resolution {
        path: String,
        width: u32,
        height: u32,
        limit_width: u32,
        limit_height: u32,
    },
    Channels {
        path: String,
        channels: u16,
        limit: u16,
    },
    Packets {
        path: String,
        limit: u64,
    },
    PacketBytes {
        path: String,
        bytes: usize,
        limit: usize,
    },
    Elements {
        path: String,
        limit: u64,
    },
    Nesting {
        path: String,
        limit: u32,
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
    DiskSpace {
        path: String,
        output: String,
        needed: u64,
        available: u64,
    },
    ContainerUnsupported {
        path: String,
        container: Container,
        writing: bool,
    },
    CodecNotCarried {
        output: String,
        container: String,
        codec: String,
    },
    NoVideoStream {
        path: String,
    },
    NoAudioStream {
        path: String,
    },
    AudioCodecUnavailable {
        path: String,
        codec: String,
        target: String,
        reason: &'static str,
    },
    AudioReencodeUnavailable {
        path: String,
        codec: String,
        target: String,
        reason: &'static str,
    },
    Protected {
        path: String,
        scheme: &'static str,
    },
    Timestamps {
        path: String,
        stream: usize,
        fault: TimestampFault,
    },
    StreamNotFound {
        path: String,
        index: usize,
        count: usize,
    },
    StreamKindMismatch {
        path: String,
        index: usize,
        wanted: &'static str,
        found: &'static str,
    },
    FidelityLoss {
        output: String,
        kinds: String,
    },
    NoProgram {
        path: String,
    },
    Streams {
        path: String,
        limit: usize,
    },
}

impl Refusal {
    pub fn kind(&self) -> &'static str {
        match self {
            Self::Duration { .. } => "video-duration-limit",
            Self::Resolution { .. } => "video-resolution-limit",
            Self::Channels { .. } => "video-channel-limit",
            Self::Packets { .. } => "video-packet-limit",
            Self::PacketBytes { .. } => "video-packet-size-limit",
            Self::Elements { .. } => "video-element-limit",
            Self::Nesting { .. } => "video-nesting-limit",
            Self::OutputBytes { .. } => "video-output-limit",
            Self::Memory { .. } => "video-needs-memory",
            Self::DiskSpace { .. } => "video-disk-space",
            Self::ContainerUnsupported { .. } => "video-container-unsupported",
            Self::CodecNotCarried { .. } => "video-codec-not-carried",
            Self::NoVideoStream { .. } => "video-no-video-stream",
            Self::NoAudioStream { .. } => "video-no-audio-stream",
            Self::AudioCodecUnavailable { .. } => "video-audio-codec-unavailable",
            Self::AudioReencodeUnavailable { .. } => "video-audio-reencode-unavailable",
            Self::Protected { .. } => "video-protected",
            Self::Timestamps { .. } => "video-timestamps",
            Self::StreamNotFound { .. } => "video-stream-not-found",
            Self::StreamKindMismatch { .. } => "video-stream-kind-mismatch",
            Self::FidelityLoss { .. } => "video-fidelity-loss",
            Self::NoProgram { .. } => "video-no-program",
            Self::Streams { .. } => "video-stream-limit",
        }
    }
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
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
            Self::Resolution {
                path,
                width,
                height,
                limit_width,
                limit_height,
            } => write!(
                f,
                "'{path}' is {width} by {height} pixels, larger than the {limit_width} by {limit_height} Iqleb converts."
            ),
            Self::Channels {
                path,
                channels,
                limit,
            } => write!(
                f,
                "'{path}' declares an audio stream of {channels} channels, more than the {limit} Iqleb converts."
            ),
            Self::Packets { path, limit } => write!(
                f,
                "'{path}' holds more than {} packets, the most Iqleb converts in one file. Convert a shorter recording instead.",
                group_digits(*limit)
            ),
            Self::PacketBytes { path, bytes, limit } => write!(
                f,
                "'{path}' holds a packet of {}, above the {} limit.",
                human_bytes(*bytes as u64),
                human_bytes(*limit as u64)
            ),
            Self::Elements { path, limit } => write!(
                f,
                "'{path}' holds more than {} container elements, the most Iqleb converts.",
                group_digits(*limit)
            ),
            Self::Nesting { path, limit } => write!(
                f,
                "'{path}' nests its container elements more than {limit} levels deep, the most Iqleb converts."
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
            Self::DiskSpace {
                path,
                output,
                needed,
                available,
            } => write!(
                f,
                "Converting '{path}' needs about {} of free disk space for '{output}', and only {} is free. Free disk space or choose another folder, then try again.",
                human_bytes(*needed),
                human_bytes(*available)
            ),
            Self::ContainerUnsupported {
                path,
                container,
                writing: false,
            } => write!(
                f,
                "'{path}' is in the {} format, and Iqleb does not convert it: {}.",
                container.label(),
                container.reason_unsupported()
            ),
            Self::ContainerUnsupported {
                path,
                container,
                writing: true,
            } => write!(
                f,
                "Cannot write '{path}': Iqleb does not write the {} format: {}.",
                container.label(),
                container.reason_unsupported()
            ),
            Self::CodecNotCarried {
                output,
                container,
                codec,
            } => write!(
                f,
                "Cannot write '{output}': {container} cannot carry {codec} streams, and Iqleb copies packets without re-encoding them. Choose a container that carries {codec}."
            ),
            Self::NoVideoStream { path } => write!(
                f,
                "'{path}' holds no video stream. Iqleb's video conversion copies the first video stream."
            ),
            Self::NoAudioStream { path } => write!(
                f,
                "'{path}' holds no audio stream, so there is no audio to extract."
            ),
            Self::AudioCodecUnavailable {
                path,
                codec,
                target,
                reason,
            } => write!(
                f,
                "Cannot extract the {codec} audio of '{path}' to {target}: {reason}. Choose a video format instead."
            ),
            Self::AudioReencodeUnavailable {
                path,
                codec,
                target,
                reason,
            } => write!(
                f,
                "Cannot extract the {codec} audio of '{path}' to {target}: {reason}. Clear the audio options to copy the stream unchanged."
            ),
            Self::Protected { path, scheme } => write!(
                f,
                "'{path}' is protected with {scheme} copy protection. Iqleb does not remove copy protection, so it cannot convert this file."
            ),
            Self::Timestamps {
                path,
                stream,
                fault,
            } => {
                let problem = match fault {
                    TimestampFault::Missing => "a packet with no timestamp",
                    TimestampFault::Backwards => "decode timestamps that go backwards",
                    TimestampFault::PresentedBeforeDecoded => {
                        "a frame presented before it is decoded"
                    }
                };
                write!(
                    f,
                    "'{path}' has {problem} in stream {stream}. Iqleb copies timestamps unchanged and does not repair them."
                )
            }
            Self::StreamNotFound { path, index, count } => write!(
                f,
                "'{path}' has no stream {index}: it holds {count} stream{}, numbered from 0. Run inspect to list them.",
                if *count == 1 { "" } else { "s" }
            ),
            Self::StreamKindMismatch {
                path,
                index,
                wanted,
                found,
            } => write!(
                f,
                "Stream {index} of '{path}' is a {found} stream, not a {wanted} stream. Run inspect to list the streams and pick a {wanted} one."
            ),
            Self::FidelityLoss { output, kinds } => write!(
                f,
                "Refusing to write '{output}': the conversion would lose fidelity ({kinds}). Nothing was written to that path."
            ),
            Self::NoProgram { path } => write!(
                f,
                "'{path}' holds no MPEG program Iqleb can read: no program association or program map table was found, so it cannot tell which streams the file carries."
            ),
            Self::Streams { path, limit } => write!(
                f,
                "'{path}' declares more than {limit} streams, the most Iqleb reads from one program."
            ),
        }
    }
}

impl std::error::Error for Refusal {}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StructureLimit {
    Elements(u64),
    Depth(u32),
    Streams(usize),
    PacketBytes(usize),
    Memory { bytes: usize, budget: usize },
}

#[derive(Debug, Error)]
pub enum VideoError {
    #[error("{0}")]
    Refused(#[from] Refusal),
    #[error(transparent)]
    Engine(#[from] IqlebError),
}

impl VideoError {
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
    #[error("the file is protected with {0}")]
    Protected(&'static str),
    #[error("a container limit was exceeded")]
    Limit(StructureLimit),
    #[error("no program was found")]
    NoProgram,
    #[error("the file is in the {} format", .0.label())]
    Container(Container),
    #[error(transparent)]
    Io(#[from] std::io::Error),
}

impl From<VideoError> for IqlebError {
    fn from(error: VideoError) -> Self {
        match error {
            VideoError::Engine(error) => error,
            VideoError::Refused(Refusal::FidelityLoss { output, kinds }) => {
                let kinds = kinds
                    .split(", ")
                    .map(|code| match code {
                        "video-streams-dropped" => NoteKind::VideoStreamsDropped.code(),
                        "video-chapters-dropped" => NoteKind::VideoChaptersDropped.code(),
                        "video-metadata-dropped" => NoteKind::VideoMetadataDropped.code(),
                        "video-stream-damage" => NoteKind::VideoStreamDamage.code(),
                        other => other.to_string(),
                    })
                    .collect::<Vec<_>>()
                    .join(", ");
                IqlebError::FidelityLoss {
                    output,
                    kinds,
                    advice: String::new(),
                }
            }
            VideoError::Refused(refusal) => IqlebError::VideoRefused {
                refusal: refusal.kind(),
                message: refusal.to_string(),
            },
        }
    }
}
