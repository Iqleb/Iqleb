use super::metadata::TagField;
use super::pcm::{ChannelLayout, SampleFormat};
use crate::note::{NoteDetail, NoteKind};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AudioNote {
    Resampled {
        from: u32,
        to: u32,
        requested: bool,
        codec: &'static str,
    },
    Remixed {
        from: ChannelLayout,
        to: ChannelLayout,
        requested: bool,
        codec: &'static str,
    },
    BitDepthReduced {
        from: SampleFormat,
        to: SampleFormat,
    },
    GenerationLoss {
        from: &'static str,
        to: &'static str,
    },
    LossyEncode {
        to: &'static str,
    },
    TagsDropped {
        container: &'static str,
        fields: Vec<TagField>,
    },
    FramesSkipped {
        count: u64,
    },
    EndMissing,
    SpeakersMoved,
}

impl AudioNote {
    pub fn code(&self) -> &'static str {
        match self {
            Self::Resampled { .. } => "audio-resampled",
            Self::Remixed { .. } => "audio-remixed",
            Self::BitDepthReduced { .. } => "audio-bit-depth-reduced",
            Self::GenerationLoss { .. } => "audio-generation-loss",
            Self::LossyEncode { .. } => "audio-lossy-encode",
            Self::TagsDropped { .. } => "audio-tags-dropped",
            Self::FramesSkipped { .. } => "audio-frames-skipped",
            Self::EndMissing => "audio-end-missing",
            Self::SpeakersMoved => "audio-speakers-moved",
        }
    }

    pub(crate) fn kind(&self) -> NoteKind {
        match self {
            Self::Resampled { .. } => NoteKind::AudioResampled,
            Self::Remixed { from, to, .. } if to.channels() < from.channels() => {
                NoteKind::AudioChannelsMixed
            }
            Self::Remixed { .. } => NoteKind::AudioChannelsDuplicated,
            Self::BitDepthReduced { .. } => NoteKind::AudioBitDepthReduced,
            Self::GenerationLoss { .. } => NoteKind::AudioGenerationLoss,
            Self::LossyEncode { .. } => NoteKind::AudioLossyEncode,
            Self::TagsDropped { .. } => NoteKind::AudioTagsDropped,
            Self::FramesSkipped { .. } => NoteKind::AudioFramesSkipped,
            Self::EndMissing => NoteKind::AudioEndMissing,
            Self::SpeakersMoved => NoteKind::AudioSpeakersMoved,
        }
    }

    pub(crate) fn detail(&self) -> NoteDetail {
        match self {
            Self::TagsDropped { fields, .. } => NoteDetail {
                columns: fields
                    .iter()
                    .map(|field| field.label().to_string())
                    .collect(),
                count: Some(fields.len() as u64),
                ..NoteDetail::new(self.kind())
            },
            Self::FramesSkipped { count } => NoteDetail {
                count: Some(*count),
                ..NoteDetail::new(self.kind())
            },
            _ => NoteDetail::new(self.kind()),
        }
    }

    pub fn is_loss(&self) -> bool {
        match self {
            Self::Remixed { from, to, .. } => to.channels() < from.channels(),
            _ => true,
        }
    }

    pub fn text(&self) -> String {
        match self {
            Self::Resampled {
                from,
                to,
                requested,
                codec,
            } => format!(
                "Resampled from {from} Hz to {to} Hz {}.",
                reason(*requested, codec, &format!("{from} Hz"))
            ),
            Self::Remixed {
                from,
                to,
                requested,
                codec,
            } => {
                let verb = if to.channels() < from.channels() {
                    format!("Mixed {from} down to {to}")
                } else {
                    format!("Duplicated {from} into {to}")
                };
                format!("{verb} {}.", reason(*requested, codec, &from.to_string()))
            }
            Self::BitDepthReduced { from, to } => {
                format!("Reduced {from} samples to {to} samples, rounded without dither.")
            }
            Self::GenerationLoss { from, to } => format!(
                "{from} and {to} are both lossy, so this conversion loses quality a second time."
            ),
            Self::LossyEncode { to } => {
                format!("{to} is lossy, so the output drops detail the lossless source holds.")
            }
            Self::FramesSkipped { count } => format!(
                "{count} damaged frame{} of the source {} skipped or replaced with silence.",
                if *count == 1 { "" } else { "s" },
                if *count == 1 { "was" } else { "were" }
            ),
            Self::EndMissing => "The source stops before its end-of-stream mark, so the end is missing; the output holds the audio up to there.".to_string(),
            Self::SpeakersMoved => "The output does not name the speakers of the source, so sound may move to other speakers.".to_string(),
            Self::TagsDropped { container, fields } => {
                let labels: Vec<_> = fields.iter().map(|field| field.label()).collect();
                format!(
                    "{} cannot be stored in {container} and {} left out: {}.",
                    counted(fields.len()),
                    if fields.len() == 1 { "was" } else { "were" },
                    labels.join(", ")
                )
            }
        }
    }
}

pub(crate) fn note_kind_code(audio_code: &str) -> Option<String> {
    let (audio_code, count) = match audio_code.split_once(": ") {
        Some((code, count)) => (code, Some(count)),
        None => (audio_code, None),
    };
    let kind = match audio_code {
        "audio-resampled" => NoteKind::AudioResampled,
        "audio-remixed" => NoteKind::AudioChannelsMixed,
        "audio-bit-depth-reduced" => NoteKind::AudioBitDepthReduced,
        "audio-generation-loss" => NoteKind::AudioGenerationLoss,
        "audio-lossy-encode" => NoteKind::AudioLossyEncode,
        "audio-tags-dropped" => NoteKind::AudioTagsDropped,
        "audio-frames-skipped" => NoteKind::AudioFramesSkipped,
        "audio-end-missing" => NoteKind::AudioEndMissing,
        "audio-speakers-moved" => NoteKind::AudioSpeakersMoved,
        _ => return None,
    };
    Some(match count {
        Some(count) => format!("{}: {count}", kind.code()),
        None => kind.code(),
    })
}

fn reason(requested: bool, codec: &str, held: &str) -> String {
    if requested {
        "as requested".to_string()
    } else {
        format!("because {codec} cannot hold {held}")
    }
}

fn counted(count: usize) -> String {
    if count == 1 {
        "1 tag field".to_string()
    } else {
        format!("{count} tag fields")
    }
}
