use crate::audio::AudioOptions;
use iqleb_image::ImageOptions;
use serde::Serialize;

use crate::format::{Codec, CsvOptions, DelimitedOutputOptions, OutputFormat, SheetSelector};
use crate::note::NoteDetail;
use crate::rich_content::{Diagnostic, PdfToDocxReport};

pub const DEFAULT_ROW_GROUP_SIZE: usize = 122_880;
pub const MIN_ROW_GROUP_SIZE: usize = 1_024;
pub const MAX_ROW_GROUP_SIZE: usize = 10_000_000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TableSplit {
    Rows(std::num::NonZeroU32),
    Column(String),
}

#[derive(Debug, Clone)]
pub struct ConvertOptions {
    pub to: OutputFormat,
    pub codec: Codec,
    pub row_group_size: usize,
    pub parquet_jobs: Option<usize>,
    pub sheet: Option<SheetSelector>,
    pub csv: CsvOptions,
    pub delimited: DelimitedOutputOptions,
    pub image: ImageOptions,
    pub audio: AudioOptions,
    pub video: crate::video::VideoSelection,
    pub archive_level: Option<u32>,
    pub pdf: crate::image_pdf::PdfPageOptions,
    pub slide_dpi: Option<u32>,
    pub fail_on_loss: bool,
    pub verify_values: bool,
    pub verify_structure: bool,
    pub frame_rate: Option<f64>,
    pub split: Option<TableSplit>,
    pub input_stands_alone: bool,
}

impl Default for ConvertOptions {
    fn default() -> Self {
        Self {
            to: OutputFormat::Parquet,
            codec: Codec::Snappy,
            row_group_size: DEFAULT_ROW_GROUP_SIZE,
            parquet_jobs: None,
            sheet: None,
            csv: CsvOptions::default(),
            delimited: DelimitedOutputOptions::default(),
            image: ImageOptions::default(),
            audio: AudioOptions::default(),
            video: crate::video::VideoSelection::default(),
            archive_level: None,
            pdf: crate::image_pdf::PdfPageOptions::default(),
            slide_dpi: None,
            fail_on_loss: false,
            verify_values: false,
            verify_structure: false,
            frame_rate: None,
            split: None,
            input_stands_alone: false,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConvertReport {
    pub rows: u64,
    pub input_bytes: u64,
    pub output_bytes: u64,
    pub notes: Vec<String>,
    #[serde(skip)]
    pub note_details: Vec<NoteDetail>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub document: Option<DocumentConversionReport>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub verification: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub image: Option<ImageReport>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub sheets: Vec<SheetReport>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SheetReport {
    pub name: String,
    pub rows: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImageReport {
    pub width: u32,
    pub height: u32,
    pub quality: u8,
    pub max_bytes: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts-export", ts(rename_all = "camelCase"))]
pub struct DocumentConversionReport {
    pub pages: Option<usize>,
    pub fallback_pages: usize,
    pub fidelity: DocumentConversionFidelity,
    pub diagnostics: Vec<Diagnostic>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts-export", ts(rename_all = "kebab-case"))]
pub enum DocumentConversionFidelity {
    MarkdownSemanticEditable,
    HtmlSemanticReadable,
    EpubSemanticReadable,
    PlainTextFlattened,
    ReflowedEditable,
    ImagePages,
    TablePages,
    SlidePages,
    PositionedSlides,
    VectorPages,
    VectorAndImagePages,
}

impl From<PdfToDocxReport> for DocumentConversionReport {
    fn from(report: PdfToDocxReport) -> Self {
        Self {
            pages: Some(report.pages),
            fallback_pages: report.fallback_pages,
            fidelity: DocumentConversionFidelity::ReflowedEditable,
            diagnostics: report.diagnostics,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum OnExisting {
    #[default]
    Replace,
    Preserve,
    Refuse,
}

impl OnExisting {
    pub fn preserving(preserve: bool) -> Self {
        if preserve {
            OnExisting::Preserve
        } else {
            OnExisting::Replace
        }
    }
}
