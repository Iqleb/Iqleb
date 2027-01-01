//! Inspection data structures and read-only reporting.

use serde::Serialize;

use crate::archive::ArchiveInspection;
use crate::font::FontInspection;
use crate::format::{Family, InputFormat};
use crate::note::NoteDetail;
use crate::rich_content::{DocxInspection, PdfInspection, PresentationInspection};
use crate::stats::{ColumnStats, StatsScope};
use crate::types::UiType;

mod archive;
mod audio;
mod document;
mod empty;
mod font;
pub use font::inspect_collection;
mod image;
mod listing;
mod model;
mod names;
mod presentation;
mod sample;
mod subtitle;
mod writer;
pub use writer::inspect_writer;
mod tabular;
#[cfg(test)]
mod tests;
mod video;

pub use audio::{AudioInspection, AudioTag, MAX_TAG_VALUE_CHARS};
pub use listing::{
    check_listed_selector, sheet_may_hold_data, sheet_names, sheets, workbook_part_reads,
};
pub use model::ModelInspection;
pub(crate) use names::{available_names, no_readable_tables_error};
pub use names::{bounded_names, no_cell_sheets_error, no_tables_error};
pub(crate) use sample::{cap_sample_cell, SAMPLE_CELL_MAX_CHARS};
pub use subtitle::{
    CaptionCount, CuePreview, SubtitleInspection, MAX_CUE_PREVIEW_CHARS, MAX_FIRST_CUES,
};
pub use tabular::{inspect, inspect_with};
pub use video::{FrameRateInspection, VideoInspection, VideoStreamInspection};

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
pub struct ColumnInfo {
    pub name: String,
    #[serde(rename = "type")]
    #[cfg_attr(feature = "ts-export", ts(rename = "type"))]
    pub ui_type: UiType,
    #[serde(rename = "arrowType")]
    #[cfg_attr(
        feature = "ts-export",
        ts(rename = "arrowType", as = "Option<String>", optional)
    )]
    pub arrow_type: String,

    pub stats: ColumnStats,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts-export", ts(rename_all = "camelCase"))]
pub struct Inspection {
    pub format: InputFormat,

    pub family: Family,
    pub columns: Vec<ColumnInfo>,

    pub row_count: Option<u64>,

    pub sample: Vec<Vec<Option<String>>>,

    pub sheet_names: Vec<String>,

    #[cfg_attr(feature = "ts-export", ts(type = "string | null", optional))]
    pub inspected_sheet: Option<String>,

    pub looks_non_tabular: bool,

    pub suggested_delimiter: Option<String>,

    pub notes: Vec<String>,

    #[serde(skip)]
    pub note_details: Vec<NoteDetail>,

    pub stats_scope: StatsScope,

    pub image: Option<ImageInspection>,

    pub document: Option<DocxInspection>,

    pub pdf: Option<PdfInspection>,

    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub audio: Option<AudioInspection>,

    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub subtitle: Option<SubtitleInspection>,

    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub archive: Option<ArchiveInspection>,

    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub video: Option<VideoInspection>,

    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub font: Option<FontInspection>,

    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub presentation: Option<PresentationInspection>,

    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub model: Option<ModelInspection>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts-export", ts(rename_all = "camelCase"))]
pub struct ImageInspection {
    pub width: u32,

    pub height: u32,

    pub color_type: String,

    pub frames: usize,

    #[cfg_attr(feature = "ts-export", ts(optional = nullable))]
    pub transparent: Option<bool>,
}
