use super::position_captions::POSITION_CAPTIONS;
use super::stream::StreamKind;
use crate::note::{NoteDetail, NoteKind};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StreamRef {
    pub index: usize,
    pub kind: StreamKind,
    pub codec: String,
}

const LISTED_STREAMS: usize = 8;

pub fn list_streams(streams: &[StreamRef]) -> String {
    let mut listed = streams
        .iter()
        .take(LISTED_STREAMS)
        .map(|stream| match stream.kind {
            StreamKind::Video | StreamKind::Audio => {
                format!(
                    "stream {} {} {}",
                    stream.index,
                    stream.kind.name(),
                    stream.codec
                )
            }
            kind => format!("stream {} {}", stream.index, kind.name()),
        })
        .collect::<Vec<_>>();
    if streams.len() > LISTED_STREAMS {
        listed.push(format!("and {} more", streams.len() - LISTED_STREAMS));
    }
    listed.join(", ")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Dropped {
    pub video: usize,
    pub audio: usize,
    pub subtitle: usize,
    pub data: usize,
    pub attachment: usize,
}

impl Dropped {
    pub fn count(&mut self, kind: StreamKind) {
        match kind {
            StreamKind::Video => self.video += 1,
            StreamKind::Audio => self.audio += 1,
            StreamKind::Subtitle => self.subtitle += 1,
            StreamKind::Data => self.data += 1,
            StreamKind::Attachment => self.attachment += 1,
        }
    }

    pub fn total(&self) -> usize {
        self.video + self.audio + self.subtitle + self.data + self.attachment
    }

    pub fn describe(&self) -> String {
        [
            (self.video, "video"),
            (self.audio, "audio"),
            (self.subtitle, "subtitle"),
            (self.data, "data"),
            (self.attachment, "attachment"),
        ]
        .into_iter()
        .filter(|(count, _)| *count > 0)
        .map(|(count, kind)| format!("{count} {kind} stream{}", plural(count)))
        .collect::<Vec<_>>()
        .join(", ")
    }
}

fn plural(count: usize) -> &'static str {
    if count == 1 {
        ""
    } else {
        "s"
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Damage {
    pub continuity_errors: u64,
    pub bad_packets: u64,
    pub discontinuities: u64,
    pub leading_frames: u64,
    pub table_changes: u64,
}

impl Damage {
    pub fn total(&self) -> u64 {
        self.continuity_errors
            + self.bad_packets
            + self.discontinuities
            + self.leading_frames
            + self.table_changes
    }

    pub fn describe(&self) -> String {
        [
            (
                self.continuity_errors,
                "lost continuity counter",
                "lost continuity counters",
            ),
            (self.bad_packets, "damaged packet", "damaged packets"),
            (
                self.discontinuities,
                "timestamp discontinuity",
                "timestamp discontinuities",
            ),
            (
                self.leading_frames,
                "leading frame before the first keyframe",
                "leading frames before the first keyframe",
            ),
            (
                self.table_changes,
                "program map change after the first",
                "program map changes after the first",
            ),
        ]
        .into_iter()
        .filter(|(count, _, _)| *count > 0)
        .map(|(count, one, many)| format!("{count} {}", if count == 1 { one } else { many }))
        .collect::<Vec<_>>()
        .join(", ")
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VideoNote {
    StreamsDropped {
        dropped: Dropped,
        streams: Vec<StreamRef>,
    },
    StreamDamage {
        damage: Damage,
    },
    ChaptersDropped {
        count: usize,
        container: String,
    },
    MetadataDropped {
        count: usize,
        container: String,
    },
    BrandFound {
        declared: String,
        found: String,
        brand: Option<String>,
    },
    AudioCopied {
        codec: String,
        target: String,
    },
    AudioReencoded {
        codec: String,
        target: String,
    },
}

impl VideoNote {
    pub fn code(&self) -> &'static str {
        match self {
            Self::StreamsDropped { .. } => "video-streams-dropped",
            Self::StreamDamage { .. } => "video-stream-damage",
            Self::ChaptersDropped { .. } => "video-chapters-dropped",
            Self::MetadataDropped { .. } => "video-metadata-dropped",
            Self::BrandFound { .. } => "video-brand-found",
            Self::AudioCopied { .. } => "video-audio-copied",
            Self::AudioReencoded { .. } => "video-audio-reencoded",
        }
    }

    pub fn is_loss(&self) -> bool {
        !matches!(
            self,
            Self::BrandFound { .. } | Self::AudioCopied { .. } | Self::AudioReencoded { .. }
        )
    }

    pub fn kind(&self) -> NoteKind {
        match self {
            Self::StreamsDropped { .. } => NoteKind::VideoStreamsDropped,
            Self::StreamDamage { .. } => NoteKind::VideoStreamDamage,
            Self::ChaptersDropped { .. } => NoteKind::VideoChaptersDropped,
            Self::MetadataDropped { .. } => NoteKind::VideoMetadataDropped,
            Self::BrandFound { .. } => NoteKind::VideoBrandFound,
            Self::AudioCopied { .. } => NoteKind::VideoAudioCopied,
            Self::AudioReencoded { .. } => NoteKind::VideoAudioReencoded,
        }
    }

    pub fn detail(&self) -> NoteDetail {
        let count = match self {
            Self::StreamsDropped { dropped, .. } => dropped.total(),
            Self::StreamDamage { damage } => damage.total() as usize,
            Self::ChaptersDropped { count, .. } | Self::MetadataDropped { count, .. } => *count,
            Self::BrandFound { found: key, .. }
            | Self::AudioCopied { codec: key, .. }
            | Self::AudioReencoded { codec: key, .. } => {
                return NoteDetail {
                    key: Some(key.clone()),
                    ..NoteDetail::new(self.kind())
                }
            }
        };
        NoteDetail {
            count: Some(count as u64),
            ..NoteDetail::new(self.kind())
        }
    }

    pub fn sentence(&self) -> String {
        match self {
            Self::StreamsDropped { dropped, streams } => {
                let positions = streams
                    .iter()
                    .any(|stream| stream.codec == POSITION_CAPTIONS);
                format!(
                    "Left out {} ({}): Iqleb copies one video stream and one audio stream, the first of each unless you select others.{}",
                    dropped.describe(),
                    list_streams(streams),
                    if positions {
                        " A caption track that holds recording positions is never copied when metadata is left out (--strip-metadata on the command line)."
                    } else {
                        ""
                    }
                )
            }
            Self::StreamDamage { damage } => format!(
                "Skipped past damage in the source stream: {}. The converted file lacks that data.",
                damage.describe()
            ),
            Self::ChaptersDropped { count, container } => format!(
                "{count} chapter{} cannot be stored in {container} and {} left out.",
                plural(*count),
                if *count == 1 { "was" } else { "were" }
            ),
            Self::MetadataDropped { count, container } => format!(
                "{count} metadata field{} cannot be stored in {container} and {} left out.",
                plural(*count),
                if *count == 1 { "was" } else { "were" }
            ),
            Self::AudioCopied { codec, target } => format!(
                "The {codec} audio was copied into {target} packet for packet, without re-encoding."
            ),
            Self::AudioReencoded { codec, target } => format!(
                "The {codec} audio was decoded and encoded again as {target}."
            ),
            Self::BrandFound {
                declared,
                found,
                brand,
            } => format!(
                "The file is named as {declared} but holds {found} data{}, so it was read as {found}.",
                brand
                    .as_ref()
                    .map(|brand| format!(" (brand '{brand}')"))
                    .unwrap_or_default()
            ),
        }
    }
}
