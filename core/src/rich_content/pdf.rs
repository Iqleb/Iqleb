use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;
use std::rc::Rc;

use flate2::{Decompress, FlushDecompress, Status};
use serde::Serialize;
use thiserror::Error;

use crate::document_security::{
    contained, is_inert_hyperlink_target, preflight_pdf, validate_xml_bytes, PdfActionKind,
    PdfBudget, PdfCacheGuard, PdfObjectRef, PdfReferenceGuard, PdfRetainGuard, ProcessingLimits,
    SafetyCode, SafetyError, WorkControl, XmlLimits,
};

use self::optional_content::{OptionalContent, PageLayers, Visibility};
use super::bidi::first_strong_direction;
use super::docx::SYMBOL_CHARACTERS;
use super::pdf_tables::preview_tables;
use super::reasons::PdfReason;
use super::symbol_fonts::{SymbolTable, ZAPF_DINGBATS_CHARACTERS};
use super::{
    document_preview_cut, drop_xml_invalid, normalize_carriage_returns, CanvasRect, CanvasSize,
    Diagnostic, DiagnosticAction, DiagnosticCode, DiagnosticLocation, DiagnosticReason,
    DiagnosticSeverity, Document, DocumentPage, DocumentPageContent, DroppedCharacter,
    DroppedPosition, EmbeddedMedia, FidelityImpact, Image, Link, MediaId, Metadata, PageElement,
    PageElementContent, Paragraph, ParagraphStyle, PdfTablePreview, PreviewBlock, RgbColor, Run,
    SimpleTable, TableCell, TableRow, TextDirection, TextStyle,
};

use self::annotations::*;
use self::content::*;
use self::encodings::*;
use self::fonts::*;
use self::images::*;
use self::interleave::*;
use self::layout::*;
use self::lexer::*;
use self::links::*;
use self::marker_cells::MarkerCells;
use self::metadata::*;
use self::objects::*;
use self::outline::*;
use self::prose_columns::*;
use self::ruled_tables::*;
use self::streams::*;
use self::structure::*;
use self::tables::*;
use self::to_unicode::*;
use self::visual_order::*;
use self::warnings::*;
use self::xmp::xmp_title;

pub use self::inspect::inspect_pdf;
#[cfg(test)]
pub(super) use self::pages::parse_pdf;
use self::pages::parse_pdf_pages;
pub use self::read::read_pdf;
pub(crate) use self::read::{read_pdf_positioned_with_control, read_pdf_with_control, PageCheck};
pub use self::types::{PdfImportReport, PdfInspection, PdfReadError};

const MAX_PAGE_ELEMENTS: usize = 50_000;

const MAX_LITERAL_BYTES: usize = 4 * 1024;
const MAX_STREAM_FILTERS: usize = 4;

const EMU_PER_POINT: f64 = 12_700.0;

fn points_to_emu(points: f64) -> Result<i64, SafetyError> {
    if !points.is_finite() {
        return Err(malformed("PDF coordinate is non-finite"));
    }
    let emu = points * EMU_PER_POINT;
    if !emu.is_finite() || emu < i64::MIN as f64 || emu > i64::MAX as f64 {
        return Err(SafetyError::new(
            SafetyCode::LimitExceeded,
            "pdf-geometry",
            "PDF coordinate cannot be represented in EMU",
        ));
    }
    Ok(emu.round() as i64)
}

fn approximate_width(text: &str, font_size: f64) -> f64 {
    text.chars().count() as f64 * font_size * 0.5
}

fn malformed(message: impl Into<String>) -> SafetyError {
    SafetyError::new(SafetyCode::Malformed, "pdf-parser", message)
}

fn unsupported(message: impl Into<String>) -> SafetyError {
    SafetyError::new(SafetyCode::UnsupportedFeature, "pdf-parser", message)
}

fn damaged_dictionary(message: &str) -> SafetyError {
    SafetyError::new(
        SafetyCode::Malformed,
        "pdf-dictionary",
        format!("the PDF is damaged: {message}"),
    )
}

fn tolerated_content_error(error: &SafetyError) -> bool {
    error.code() == SafetyCode::UnsupportedContent
        || (error.code() == SafetyCode::Malformed && error.stage() == "pdf-dictionary")
}

fn unsupported_content(message: impl Into<String>) -> SafetyError {
    SafetyError::new(SafetyCode::UnsupportedContent, "pdf-contents", message)
}

fn safety_error(path: &str, error: SafetyError) -> PdfReadError {
    PdfReadError::Refused {
        path: path.to_owned(),
        code: error.code().as_str(),
        stage: error.stage(),
        message: error.detail().to_owned(),
    }
}

fn push_preview(preview: &mut String, text: &str) {
    const MAX_PREVIEW_CHARS: usize = 2_000;
    if preview.chars().count() >= MAX_PREVIEW_CHARS {
        return;
    }
    if !preview.is_empty() {
        preview.push(' ');
    }
    for character in text
        .chars()
        .take(MAX_PREVIEW_CHARS - preview.chars().count())
    {
        preview.push(character);
    }
}

mod annotations;
mod arabic_fold;
mod content;
mod encodings;
mod fonts;
mod images;
mod inspect;
mod interleave;
mod layout;
mod lexer;
mod links;
mod marker_cells;
mod metadata;
mod objects;
mod optional_content;
mod outline;
mod pages;
mod prose_columns;
mod read;
mod ruled_tables;
mod standard_widths;
mod streams;
mod structure;
mod tables;
mod to_unicode;
mod types;
mod visual_order;
mod warnings;
mod xmp;

#[cfg(test)]
mod annotations_tests;
#[cfg(test)]
mod arabic_fold_tests;
#[cfg(test)]
mod category_cache_tests;
#[cfg(test)]
mod composite_fonts_tests;
#[cfg(test)]
mod composite_refusals_tests;
#[cfg(test)]
mod content_tests;
#[cfg(test)]
mod encodings_tests;
#[cfg(test)]
mod fonts_tests;
#[cfg(test)]
mod hex_strings_tests;
#[cfg(test)]
mod images_tests;
#[cfg(test)]
mod kept_text_budget_tests;
#[cfg(test)]
mod layout_tests;
#[cfg(test)]
mod links_tests;
#[cfg(test)]
mod object_streams_tests;
#[cfg(test)]
mod optional_content_tests;
#[cfg(test)]
mod pdf_preflight_work_tests;
#[cfg(test)]
mod pdf_reader_action_scan_work_tests;
#[cfg(test)]
mod pdf_reader_annotation_work_tests;
#[cfg(test)]
mod pdf_reader_cell_work_tests;
#[cfg(test)]
mod pdf_reader_layout_work_tests;
#[cfg(test)]
mod pdf_reader_line_cluster_tests;
#[cfg(test)]
mod pdf_reader_metadata_work_tests;
#[cfg(test)]
mod pdf_reader_page_work_tests;
#[cfg(test)]
mod pdf_reader_path_cap_tests;
#[cfg(test)]
mod pdf_reader_path_work_tests;
#[cfg(test)]
mod pdf_reader_prose_work_tests;
#[cfg(test)]
mod pdf_reader_repeated_work_tests;
#[cfg(test)]
mod pdf_reader_ruled_work_tests;
#[cfg(test)]
mod pdf_reader_table_split_tests;
#[cfg(test)]
mod pdf_reader_table_work_tests;
#[cfg(test)]
mod shared_resources_tests;
#[cfg(test)]
mod simple_font_codespace_tests;
#[cfg(test)]
mod streams_sync_flush_tests;
#[cfg(test)]
mod streams_tests;
#[cfg(test)]
mod streams_truncated_tests;
#[cfg(test)]
mod structure_tests;
#[cfg(test)]
mod table_direction_tests;
#[cfg(test)]
mod test_support;
#[cfg(test)]
mod to_unicode_tests;
#[cfg(test)]
mod type3_widths_tests;
#[cfg(test)]
mod utf8_fold_tests;
#[cfg(test)]
mod visual_order_actual_text_tests;
#[cfg(test)]
mod visual_order_tests;
#[cfg(test)]
mod warnings_tests;
