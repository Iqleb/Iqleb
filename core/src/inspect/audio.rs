use serde::Serialize;

use std::path::Path;

use super::Inspection;
use crate::audio::{self, AudioTags, NumberOf, PcmDecoder, StreamInfo, TagField};
use crate::format::{Family, InputFormat};
use crate::{Detail, IqlebError};

pub const MAX_TAG_VALUE_CHARS: usize = 200;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
pub struct AudioTag {
    pub field: &'static str,
    pub value: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
pub struct AudioInspection {
    pub container: String,
    pub codec: String,
    pub lossy: bool,
    pub duration_seconds: Option<f64>,
    pub sample_rate: u32,
    pub channels: u16,
    pub bit_depth: Option<u16>,
    pub bitrate_bps: Option<u32>,
    pub tag_count: usize,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "ts-export", ts(as = "Option<Vec<AudioTag>>", optional))]
    pub tags: Vec<AudioTag>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-export", ts(optional, type = "number"))]
    pub cover_bytes: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub cover_mime: Option<String>,
}

fn capped(value: &str) -> String {
    value.chars().take(MAX_TAG_VALUE_CHARS).collect()
}

fn numbered(value: NumberOf) -> String {
    match value.total {
        Some(total) => format!("{}/{total}", value.number),
        None => value.number.to_string(),
    }
}

fn shown_tags(tags: &AudioTags) -> Vec<AudioTag> {
    let text = |value: &Option<String>| value.as_deref().map(capped);
    [
        (TagField::Title, text(&tags.title)),
        (TagField::Artist, text(&tags.artist)),
        (TagField::Album, text(&tags.album)),
        (TagField::AlbumArtist, text(&tags.album_artist)),
        (TagField::Track, tags.track.map(numbered)),
        (TagField::Disc, tags.disc.map(numbered)),
        (TagField::Year, tags.year.map(|year| year.to_string())),
        (TagField::Genre, text(&tags.genre)),
        (TagField::Comment, text(&tags.comment)),
    ]
    .into_iter()
    .filter_map(|(field, value)| {
        value.map(|value| AudioTag {
            field: field.label(),
            value,
        })
    })
    .collect()
}

impl AudioInspection {
    pub fn from_stream(info: &StreamInfo, tags: &AudioTags) -> Self {
        Self {
            container: info.container.to_string(),
            codec: info.codec.name.to_string(),
            lossy: info.codec.lossy,
            duration_seconds: info.duration_seconds(),
            sample_rate: info.spec.sample_rate,
            channels: info.spec.layout.channels(),
            bit_depth: info.bit_depth,
            bitrate_bps: info.bitrate_bps,
            tag_count: tags.count(),
            tags: shown_tags(tags),
            cover_bytes: tags.cover.as_ref().map(|cover| cover.data.len() as u64),
            cover_mime: tags.cover.as_ref().map(|cover| capped(&cover.mime)),
        }
    }
}

pub(super) fn inspect_audio(input: &Path, format: InputFormat) -> Result<Inspection, IqlebError> {
    let decoder = audio::open_decoder(format, input).map_err(|error| match error {
        audio::CodecError::Io(error) => IqlebError::io(input, error),
        audio::CodecError::Refused(refusal) => audio::AudioError::Refused(refusal).into(),
        audio::CodecError::Damaged(message) | audio::CodecError::Unsupported(message) => {
            IqlebError::read_ours(input, message, Detail::media_refused)
        }
    })?;
    let audio = AudioInspection::from_stream(decoder.info(), decoder.tags());
    Ok(Inspection {
        audio: Some(audio),
        ..Inspection::empty(format, Family::Audio)
    })
}
