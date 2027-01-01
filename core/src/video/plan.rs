use std::fmt;
use std::path::Path;

use super::container::Container;
use super::error::Refusal;
use super::notes::{Dropped, StreamRef, VideoNote};
use super::private_tags::carried_tags;
use super::stream::{Codec, ContainerInfo, StreamDetail, StreamInfo, StreamKind};
use crate::read::dimensions::group_digits;
use iqleb_formats::Maturity;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct VideoSelection {
    pub video_stream: Option<usize>,
    pub audio_stream: Option<usize>,
}

impl VideoSelection {
    pub fn is_explicit(&self) -> bool {
        self.video_stream.is_some() || self.audio_stream.is_some()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct VideoOptions {
    pub fail_on_loss: bool,
    pub selection: VideoSelection,
    pub strip_metadata: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MuxerCaps {
    pub container: &'static str,
    pub codecs: Vec<Codec>,
    pub chapters: bool,
    pub metadata: bool,
    pub timed_text: bool,
    pub audio_only: bool,
}

impl MuxerCaps {
    pub fn for_container(container: Container) -> Self {
        Self {
            container: container.label(),
            codecs: container.carried().to_vec(),
            chapters: container.carries_chapters(),
            metadata: container.carries_chapters(),
            timed_text: container.carries_timed_text(),
            audio_only: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    pub output: ContainerInfo,
    pub map: Vec<Option<usize>>,
    pub dropped: Dropped,
    pub dropped_streams: Vec<StreamRef>,
    pub kept: Vec<usize>,
    pub notes: Vec<VideoNote>,
}

fn slot_of(kind: StreamKind) -> Option<usize> {
    match kind {
        StreamKind::Video => Some(0),
        StreamKind::Audio => Some(1),
        _ => None,
    }
}

fn choose_streams(
    input: &Path,
    info: &ContainerInfo,
    options: &VideoOptions,
    audio_only: bool,
) -> Result<[Option<usize>; 2], Refusal> {
    let mut chosen = [None; 2];
    for (slot, wanted) in [
        options.selection.video_stream,
        options.selection.audio_stream,
    ]
    .into_iter()
    .enumerate()
    {
        if audio_only && slot == 0 {
            continue;
        }
        let Some(index) = wanted else {
            chosen[slot] = info
                .streams
                .iter()
                .position(|stream| slot_of(stream.kind()) == Some(slot));
            continue;
        };
        let path = input.display().to_string();
        let Some(stream) = info.streams.get(index) else {
            return Err(Refusal::StreamNotFound {
                path,
                index,
                count: info.streams.len(),
            });
        };
        if slot_of(stream.kind()) != Some(slot) {
            return Err(Refusal::StreamKindMismatch {
                path,
                index,
                wanted: [StreamKind::Video, StreamKind::Audio][slot].name(),
                found: stream.kind().name(),
            });
        }
        chosen[slot] = Some(index);
    }
    Ok(chosen)
}

pub fn choose_audio_stream(
    input: &Path,
    info: &ContainerInfo,
    audio_stream: Option<usize>,
) -> Result<usize, Refusal> {
    let options = VideoOptions {
        fail_on_loss: false,
        selection: VideoSelection {
            video_stream: None,
            audio_stream,
        },
        strip_metadata: false,
    };
    choose_streams(input, info, &options, true)?[1].ok_or_else(|| Refusal::NoAudioStream {
        path: input.display().to_string(),
    })
}

fn check_container(path: &Path, name: &str, writing: bool) -> Result<(), Refusal> {
    match Container::parse(name) {
        Some(container)
            if !(if writing {
                container.writes()
            } else {
                container.reads()
            }) =>
        {
            Err(Refusal::ContainerUnsupported {
                path: path.display().to_string(),
                container,
                writing,
            })
        }
        _ => Ok(()),
    }
}

pub fn build(
    input: &Path,
    output: &Path,
    info: &ContainerInfo,
    caps: &MuxerCaps,
    options: &VideoOptions,
) -> Result<Plan, Refusal> {
    check_container(input, &info.container, false)?;
    check_container(output, caps.container, true)?;
    let chosen = choose_streams(input, info, options, caps.audio_only)?;
    let mut map: Vec<Option<usize>> = info.streams.iter().map(|_| None).collect();
    let mut dropped = Dropped::default();
    let mut dropped_streams = Vec::new();
    let mut selected: Vec<StreamInfo> = Vec::new();
    let mut kept = Vec::new();
    let text = caps
        .timed_text
        .then(|| {
            info.streams.iter().position(|stream| {
                stream.kind() == StreamKind::Subtitle && stream.codec == Codec::TimedText
            })
        })
        .flatten();
    for (index, stream) in info.streams.iter().enumerate() {
        if chosen.contains(&Some(index)) || text == Some(index) {
            map[index] = Some(selected.len());
            selected.push(stream.clone());
            kept.push(index);
        } else if !(caps.audio_only && stream.kind() == StreamKind::Video) {
            dropped.count(stream.kind());
            dropped_streams.push(StreamRef {
                index,
                kind: stream.kind(),
                codec: stream.codec.name().to_string(),
            });
        }
    }
    let path = || input.display().to_string();
    if caps.audio_only {
        if chosen[1].is_none() {
            return Err(Refusal::NoAudioStream { path: path() });
        }
    } else if chosen[0].is_none() {
        return Err(Refusal::NoVideoStream { path: path() });
    }
    if let Some(stream) = selected
        .iter()
        .find(|s| s.kind() != StreamKind::Subtitle && !caps.codecs.contains(&s.codec))
    {
        return Err(Refusal::CodecNotCarried {
            output: output.display().to_string(),
            container: caps.container.to_string(),
            codec: stream.codec.name().to_string(),
        });
    }
    let mut notes = Vec::new();
    if dropped.total() > 0 {
        notes.push(VideoNote::StreamsDropped {
            dropped,
            streams: dropped_streams.clone(),
        });
    }
    let chapter_limit = if caps.chapters {
        Container::parse(caps.container).map_or(usize::MAX, Container::chapter_limit)
    } else {
        0
    };
    let mut chapters = info.chapters.clone();
    chapters.truncate(chapter_limit);
    if chapters.len() < info.chapters.len() {
        notes.push(VideoNote::ChaptersDropped {
            count: info.chapters.len() - chapters.len(),
            container: caps.container.to_string(),
        });
    }
    let metadata = carried_tags(&info.metadata, options.strip_metadata);
    let metadata = if caps.metadata || metadata.is_empty() {
        metadata
    } else {
        notes.push(VideoNote::MetadataDropped {
            count: metadata.len(),
            container: caps.container.to_string(),
        });
        Vec::new()
    };
    if options.fail_on_loss && !notes.is_empty() {
        return Err(Refusal::FidelityLoss {
            output: output.display().to_string(),
            kinds: notes
                .iter()
                .map(VideoNote::code)
                .collect::<Vec<_>>()
                .join(", "),
        });
    }
    let declared = selected
        .iter()
        .map(|stream| stream.declared_packets)
        .sum::<Option<u64>>();
    Ok(Plan {
        output: ContainerInfo {
            container: caps.container.to_string(),
            streams: selected,
            chapters,
            metadata,
            duration_micros: info.duration_micros,
            bitrate_bps: None,
            declared_packets: declared,
            elements: 0,
            nesting_depth: 0,
            brand: None,
        },
        map,
        dropped,
        dropped_streams,
        kept,
        notes,
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlanDescription {
    Remux {
        target: String,
        tier: Maturity,
        copies: Vec<String>,
        kept: Vec<StreamRef>,
        left_out: Vec<StreamRef>,
        dropped: Dropped,
        chapters: usize,
        metadata: usize,
    },
    Refuse(Refusal),
}

fn copy_line(stream: &StreamInfo, index: Option<usize>) -> String {
    let at = index.map_or_else(String::new, |index| format!(" stream {index}"));
    match &stream.detail {
        StreamDetail::Video(video) => {
            let rate = match (video.frame_rate.is_variable(), video.frame_rate.fps()) {
                (true, _) => ", variable frame rate".to_string(),
                (false, Some(fps)) => format!(", {fps:.3} fps").replace(".000 fps", " fps"),
                (false, None) => String::new(),
            };
            format!(
                "copy video{at} {} ({}x{}{rate})",
                stream.codec.name(),
                video.width,
                video.height
            )
        }
        StreamDetail::Audio(audio) => format!(
            "copy audio{at} {} ({} Hz, {} channel{})",
            stream.codec.name(),
            group_digits(u64::from(audio.sample_rate)),
            audio.channels,
            if audio.channels == 1 { "" } else { "s" }
        ),
        _ => format!("copy {}{at} stream", stream.kind().name()),
    }
}

pub fn describe(
    input: &Path,
    output: &Path,
    info: &ContainerInfo,
    caps: &MuxerCaps,
    options: &VideoOptions,
) -> PlanDescription {
    match build(input, output, info, caps, options) {
        Ok(plan) => PlanDescription::Remux {
            target: caps.container.to_string(),
            tier: Container::parse(caps.container)
                .and_then(Container::tier)
                .unwrap_or(Maturity::Beta),
            copies: plan
                .output
                .streams
                .iter()
                .zip(&plan.kept)
                .map(|(stream, index)| {
                    copy_line(stream, options.selection.is_explicit().then_some(*index))
                })
                .collect(),
            kept: plan
                .output
                .streams
                .iter()
                .zip(&plan.kept)
                .map(|(stream, index)| StreamRef {
                    index: *index,
                    kind: stream.kind(),
                    codec: stream.codec.name().to_string(),
                })
                .collect(),
            left_out: plan.dropped_streams,
            dropped: plan.dropped,
            chapters: plan.output.chapters.len(),
            metadata: plan.output.metadata.len(),
        },
        Err(refusal) => PlanDescription::Refuse(refusal),
    }
}

impl fmt::Display for PlanDescription {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Remux {
                target,
                tier,
                copies,
                dropped,
                chapters,
                metadata,
                ..
            } => {
                write!(
                    f,
                    "Remux to {target} ({}): {}",
                    tier.token(),
                    copies.join(", ")
                )?;
                if dropped.total() > 0 {
                    write!(f, "; leave out {}", dropped.describe())?;
                }
                if *chapters > 0 || *metadata > 0 {
                    write!(
                        f,
                        "; carry {chapters} chapters and {metadata} metadata fields"
                    )?;
                }
                write!(f, ".")
            }
            Self::Refuse(refusal) => write!(f, "Refuse: {refusal}"),
        }
    }
}
