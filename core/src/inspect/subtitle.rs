use serde::Serialize;

use std::path::Path;

use super::Inspection;
use crate::convert::subtitle::read_caption_file;
use crate::format::{Family, InputEncoding, InputFormat};
use crate::subtitle::{Cue, Span, Style};
use crate::IqlebError;

pub const MAX_FIRST_CUES: usize = 10;
pub const MAX_CUE_PREVIEW_CHARS: usize = 500;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
pub struct CaptionCount {
    pub key: String,
    pub label: String,
    pub count: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
pub struct CuePreview {
    #[cfg_attr(feature = "ts-export", ts(type = "number"))]
    pub start_ms: u64,
    #[cfg_attr(feature = "ts-export", ts(type = "number"))]
    pub end_ms: u64,
    pub text: String,
    pub italic: bool,
}

fn cue_preview(cue: &Cue) -> CuePreview {
    let text: String = cue
        .spans
        .iter()
        .filter_map(|span| match span {
            Span::Text(text) => Some(text.as_str()),
            _ => None,
        })
        .flat_map(str::chars)
        .skip_while(|character| character.is_whitespace())
        .take(MAX_CUE_PREVIEW_CHARS)
        .collect();
    CuePreview {
        start_ms: cue.start,
        end_ms: cue.end,
        text: text.trim_end().to_owned(),
        italic: cue.spans.contains(&Span::Open(Style::Italic)),
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
pub struct SubtitleInspection {
    pub cues: usize,
    #[cfg_attr(feature = "ts-export", ts(type = "number | null"))]
    pub first_ms: Option<u64>,
    #[cfg_attr(feature = "ts-export", ts(type = "number | null"))]
    pub last_ms: Option<u64>,
    pub encoding: String,
    pub byte_order_mark: bool,
    pub markup: Vec<CaptionCount>,
    pub timing: Vec<CaptionCount>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "ts-export", ts(as = "Option<Vec<CuePreview>>", optional))]
    pub first_cues: Vec<CuePreview>,
}

pub(super) fn inspect_subtitle(
    input: &Path,
    format: InputFormat,
    encoding: Option<InputEncoding>,
) -> Result<Inspection, IqlebError> {
    let (captions, read) = read_caption_file(input, format, encoding, None)?;
    let span = captions.span();
    let subtitle = SubtitleInspection {
        cues: captions.cues.len(),
        first_ms: span.map(|(first, _)| first),
        last_ms: span.map(|(_, last)| last),
        encoding: read.encoding.tag().to_owned(),
        byte_order_mark: read.byte_order_mark,
        markup: captions
            .constructs()
            .into_iter()
            .map(|(construct, count)| CaptionCount {
                key: construct.key().to_owned(),
                label: construct.label().to_owned(),
                count,
            })
            .collect(),
        timing: captions
            .timing_issues()
            .into_iter()
            .map(|(issue, count)| CaptionCount {
                key: issue.key().to_owned(),
                label: issue.label().to_owned(),
                count,
            })
            .collect(),
        first_cues: captions
            .cues
            .iter()
            .take(MAX_FIRST_CUES)
            .map(cue_preview)
            .collect(),
    };
    Ok(Inspection {
        subtitle: Some(subtitle),
        ..Inspection::empty(format, Family::Subtitle)
    })
}
