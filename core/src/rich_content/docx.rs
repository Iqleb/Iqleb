// DOCX semantic import.

use std::collections::hash_map::Entry;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs::File;
use std::io::{Cursor, Read, Seek, SeekFrom};
use std::path::Path;

use quick_xml::events::{BytesStart, Event};
use quick_xml::name::ResolveResult;
use quick_xml::reader::{NsReader, Reader};
use serde::Serialize;
use thiserror::Error;
use zip::ZipArchive;

use crate::document_security::{
    contained, expansion_ceiling, is_inert_hyperlink_target, validate_docx_ooxml,
    BoundedEntryReader, PackageManifest, ProcessingLimits, SafetyCode, SafetyError, SelectedXml,
    WorkControl,
};

use super::reasons::DocxReason;
use super::rtf::Charset;
use super::symbol_fonts::SymbolTable;
use super::{
    document_preview_cut, CanvasSize, Diagnostic, DiagnosticAction, DiagnosticCode,
    DiagnosticLocation, DiagnosticReason, Document, DocumentBlock, DocumentSection, EmbeddedMedia,
    FidelityImpact, HeaderFooter, HeaderFooterId, HeaderFooterSet, HeadingLevel, Image,
    InlineImage, Link, ListItem, MediaId, Metadata, Paragraph, ParagraphAlignment, ParagraphStyle,
    PreviewBlock, PreviewRole, RgbColor, Run, SimpleTable, TableCell, TableRow, TextDirection,
    TextStyle,
};

use self::diagnostics::*;
use self::document::*;
use self::drawings::*;
use self::dropcap::*;
use self::hyperlinks::*;
pub use self::inspection::summarize_document;
pub(crate) use self::inspection::summarize_with_roles;
use self::math::*;
use self::notes::*;
use self::numbering::*;
use self::package::*;
use self::paragraph::*;
use self::runs::*;
use self::sections::*;
use self::styles::*;
use self::symbols::*;
pub(super) use self::symbols::{SymbolField, SymbolFont, MAX_NAMED_SYMBOL_FIELDS};
use self::tables::*;
use self::xml::*;

const MAIN_PART_ALIAS: &str = "word/document.xml";
const MAX_MODEL_NODES: u64 = 200_000;
const MAX_RETAINED_MEDIA_BYTES: u64 = 64 * 1024 * 1024;
const MAX_DIAGNOSTICS: usize = 1_024;
const MAX_GRID_SPAN: usize = 63;
const MAX_FIELD_DEPTH: usize = 64;
const MAX_FIELD_INSTRUCTION_BYTES: usize = 4_096;
const MAX_REFERENCED_NOTES: usize = 10_000;
const MAX_PREVIEW_CHARS: usize = 2_000;

const TRANSITIONAL_WORDPROCESSING_NAMESPACE: &str =
    "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
const STRICT_WORDPROCESSING_NAMESPACE: &str = "http://purl.oclc.org/ooxml/wordprocessingml/main";
const CONTENT_TYPES_NAMESPACE: &str =
    "http://schemas.openxmlformats.org/package/2006/content-types";
const DOCX_MAIN_CONTENT_TYPE: &str =
    "application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml";

const TRANSITIONAL_RELATIONSHIP_BASE: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/";
const STRICT_RELATIONSHIP_BASE: &str = "http://purl.oclc.org/ooxml/officeDocument/relationships/";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DocxImportReport {
    pub document: Document,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts-export", ts(rename_all = "camelCase"))]
pub struct DocxInspection {
    pub sections: usize,
    pub paragraphs: usize,
    pub runs: usize,
    pub headings: usize,
    pub tables: usize,
    pub images: usize,
    pub hyperlinks: usize,
    pub header_paragraphs: usize,
    pub footer_paragraphs: usize,
    pub characters: usize,
    pub text_preview: String,
    pub diagnostics: Vec<Diagnostic>,
    #[serde(skip)]
    pub preview_blocks: Vec<PreviewBlock>,
    #[serde(skip)]
    pub preview_truncated: bool,
}

#[derive(Debug, Error)]
pub enum DocxReadError {
    #[error("Could not read '{path}': {source}")]
    Io {
        path: String,
        #[source]
        source: std::io::Error,
    },
    #[error("'{path}' cannot be imported as DOCX ({code} at {stage}): {message}")]
    Refused {
        path: String,
        code: &'static str,
        stage: &'static str,
        message: String,
    },
}

impl DocxReadError {
    pub const fn kind(&self) -> &'static str {
        match self {
            Self::Io { .. } => "io",
            Self::Refused { code, .. } => code,
        }
    }
}

pub fn read_docx(input: &Path) -> Result<DocxImportReport, DocxReadError> {
    read_docx_with_control(input, &WorkControl::default())
}

pub fn read_docx_for_text(input: &Path) -> Result<DocxImportReport, DocxReadError> {
    read_docx_with_media(input, &WorkControl::default(), false)
}

pub(crate) fn read_docx_with_control(
    input: &Path,
    control: &WorkControl,
) -> Result<DocxImportReport, DocxReadError> {
    read_docx_with_media(input, control, true)
}

fn read_docx_with_media(
    input: &Path,
    control: &WorkControl,
    retain_media: bool,
) -> Result<DocxImportReport, DocxReadError> {
    let path = input.display().to_string();
    let mut file = File::open(input).map_err(|source| DocxReadError::Io {
        path: path.clone(),
        source,
    })?;
    let input_len = file
        .metadata()
        .map_err(|source| DocxReadError::Io {
            path: path.clone(),
            source,
        })?
        .len();
    let limits = ProcessingLimits::default();
    control
        .checkpoint()
        .map_err(|error| safety_error(&path, error))?;
    let manifest = validate_docx_ooxml(&mut file, &limits, control)
        .map_err(|error| safety_error(&path, error))?;

    file.seek(SeekFrom::Start(0))
        .map_err(|source| DocxReadError::Io {
            path: path.clone(),
            source,
        })?;
    let mut archive = ZipArchive::new(file).map_err(|error| {
        safety_error(
            &path,
            SafetyError::new(SafetyCode::Malformed, "docx-package", error.to_string()),
        )
    })?;
    let mut relationships = RelationshipIndex::from_manifest(&manifest, &path)?;
    let main_part = relationships
        .main_part()
        .map_err(|error| safety_error(&path, error))?;
    if !manifest.entries().contains("[Content_Types].xml") {
        return Err(safety_error(
            &path,
            SafetyError::new(
                SafetyCode::Malformed,
                "docx-package",
                "DOCX package is missing [Content_Types].xml",
            ),
        ));
    }

    let mut reads = Reads::default();
    let mut warnings = Warnings::default();
    let content_types_xml = read_xml_part(
        &mut archive,
        "[Content_Types].xml",
        input_len,
        &limits,
        control,
        &mut reads,
    )
    .map_err(|error| safety_error(&path, error))?;
    let document_xml = read_xml_part(
        &mut archive,
        &main_part,
        input_len,
        &limits,
        control,
        &mut reads,
    )
    .map_err(|error| safety_error(&path, error))?;
    validate_docx_identity(&content_types_xml, &document_xml, &main_part)
        .map_err(|error| safety_error(&path, error))?;
    relationships.alias_main_part(&main_part);
    let metadata = read_optional_part(
        &mut archive,
        &manifest,
        "docProps/core.xml",
        input_len,
        &limits,
        control,
        &mut reads,
    )
    .map_err(|error| safety_error(&path, error))?
    .map(|bytes| parse_metadata(&bytes, control))
    .transpose()
    .map_err(|error| safety_error(&path, error))?
    .unwrap_or_default();
    let mut style_index = read_optional_part(
        &mut archive,
        &manifest,
        &related_part(&relationships, "styles", "word/styles.xml"),
        input_len,
        &limits,
        control,
        &mut reads,
    )
    .map_err(|error| safety_error(&path, error))?
    .map(|bytes| parse_style_index(&bytes, control))
    .transpose()
    .map_err(|error| safety_error(&path, error))?
    .unwrap_or_default();
    style_index.numbering = read_optional_part(
        &mut archive,
        &manifest,
        &related_part(&relationships, "numbering", "word/numbering.xml"),
        input_len,
        &limits,
        control,
        &mut reads,
    )
    .map_err(|error| safety_error(&path, error))?
    .map(|bytes| parse_numbering(&bytes, control))
    .transpose()
    .map_err(|error| safety_error(&path, error))?
    .unwrap_or_default();

    let parsed = contained("docx-semantic-parser", control, || {
        parse_document(
            &document_xml,
            &relationships,
            &mut style_index,
            control,
            &mut warnings,
        )
    })
    .map_err(|error| safety_error(&path, error))?;

    let mut media = BTreeMap::new();
    let mut header_footers = BTreeMap::new();
    let mut model_budget = ModelBudget {
        retain_media,
        ..ModelBudget::default()
    };
    let mut sections = resolve_sections(
        parsed.sections,
        &relationships,
        &mut style_index,
        &mut archive,
        &manifest,
        input_len,
        &limits,
        control,
        &mut reads,
        &mut warnings,
        &mut media,
        &mut header_footers,
        &mut model_budget,
    )
    .map_err(|error| safety_error(&path, error))?;
    let note_blocks = contained("docx-notes-parser", control, || {
        read_notes(
            &relationships,
            &mut style_index,
            &mut archive,
            &manifest,
            input_len,
            &limits,
            control,
            &mut reads,
            &mut warnings,
        )
    })
    .map_err(|error| safety_error(&path, error))?;
    if let Some(last) = sections.last_mut() {
        last.blocks.extend(note_blocks);
    }
    warnings
        .note_symbol_letters()
        .map_err(|error| safety_error(&path, error))?;

    let mut document = Document {
        metadata,
        media,
        header_footers,
        sections,
        pages: Vec::new(),
        diagnostics: warnings.finish(),
    };
    apply_style_index(&mut document, &style_index);
    enforce_document_model_budget(&document).map_err(|error| safety_error(&path, error))?;
    document.validate().map_err(|error| {
        safety_error(
            &path,
            SafetyError::new(
                SafetyCode::Malformed,
                "docx-model",
                format!("DOCX subset produced an invalid canonical document: {error:?}"),
            ),
        )
    })?;

    Ok(DocxImportReport { document })
}

pub fn inspect_docx(input: &Path) -> Result<DocxInspection, DocxReadError> {
    let report = read_docx(input)?;
    Ok(summarize_document(&report.document))
}

pub(super) const SYMBOL_CHARACTERS: SymbolTable = [
    0x0020, 0x0021, 0x2200, 0x0023, 0x2203, 0x0025, 0x0026, 0x220B, 0x0028, 0x0029, 0x2217, 0x002B,
    0x002C, 0x2212, 0x002E, 0x002F, 0x0030, 0x0031, 0x0032, 0x0033, 0x0034, 0x0035, 0x0036, 0x0037,
    0x0038, 0x0039, 0x003A, 0x003B, 0x003C, 0x003D, 0x003E, 0x003F, 0x2245, 0x0391, 0x0392, 0x03A7,
    0x0394, 0x0395, 0x03A6, 0x0393, 0x0397, 0x0399, 0x03D1, 0x039A, 0x039B, 0x039C, 0x039D, 0x039F,
    0x03A0, 0x0398, 0x03A1, 0x03A3, 0x03A4, 0x03A5, 0x03C2, 0x03A9, 0x039E, 0x03A8, 0x0396, 0x005B,
    0x2234, 0x005D, 0x22A5, 0x005F, 0x203E, 0x03B1, 0x03B2, 0x03C7, 0x03B4, 0x03B5, 0x03C6, 0x03B3,
    0x03B7, 0x03B9, 0x03D5, 0x03BA, 0x03BB, 0x03BC, 0x03BD, 0x03BF, 0x03C0, 0x03B8, 0x03C1, 0x03C3,
    0x03C4, 0x03C5, 0x03D6, 0x03C9, 0x03BE, 0x03C8, 0x03B6, 0x007B, 0x007C, 0x007D, 0x223C, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0x20AC, 0x03D2, 0x2032, 0x2264, 0x2044, 0x221E, 0x0192, 0x2663, 0x2666, 0x2665, 0x2660, 0x2194,
    0x2190, 0x2191, 0x2192, 0x2193, 0x00B0, 0x00B1, 0x2033, 0x2265, 0x00D7, 0x221D, 0x2202, 0x2022,
    0x00F7, 0x2260, 0x2261, 0x2248, 0x2026, 0x23D0, 0x23AF, 0x21B5, 0x2135, 0x2111, 0x211C, 0x2118,
    0x2297, 0x2295, 0x2205, 0x2229, 0x222A, 0x2283, 0x2287, 0x2284, 0x2282, 0x2286, 0x2208, 0x2209,
    0x2220, 0x2207, 0x00AE, 0x00A9, 0x2122, 0x220F, 0x221A, 0x22C5, 0x00AC, 0x2227, 0x2228, 0x21D4,
    0x21D0, 0x21D1, 0x21D2, 0x21D3, 0x25CA, 0x3008, 0x00AE, 0x00A9, 0x2122, 0x2211, 0x239B, 0x239C,
    0x239D, 0x23A1, 0x23A2, 0x23A3, 0x23A7, 0x23A8, 0x23A9, 0x23AA, 0, 0x3009, 0x222B, 0x2320,
    0x23AE, 0x2321, 0x239E, 0x239F, 0x23A0, 0x23A4, 0x23A5, 0x23A6, 0x23AB, 0x23AC, 0x23AD,
];
const WINGDINGS_CHARACTERS: SymbolTable = [
    0x0020, 0x1F589, 0x2702, 0x2701, 0x1F453, 0x1F56D, 0x1F56E, 0x1F56F, 0x1F57F, 0x2706, 0x1F582,
    0x1F583, 0x1F4EA, 0x1F4EB, 0x1F4EC, 0x1F4ED, 0x1F5C0, 0x1F5C1, 0x1F5CE, 0x1F5CF, 0x1F5D0,
    0x1F5C4, 0x231B, 0x1F5AE, 0x1F5B0, 0x1F5B2, 0x1F5B3, 0x1F5B4, 0x1F5AB, 0x1F5AC, 0x2707, 0x270D,
    0x1F58E, 0x270C, 0x1F58F, 0x1F44D, 0x1F44E, 0x261C, 0x261E, 0x261D, 0x261F, 0x1F590, 0x263A,
    0x1F610, 0x2639, 0x1F4A3, 0x1F571, 0x1F3F3, 0x1F3F1, 0x2708, 0x263C, 0x1F322, 0x2744, 0x1F546,
    0x271E, 0x1F548, 0x2720, 0x2721, 0x262A, 0x262F, 0x1F549, 0x2638, 0x2648, 0x2649, 0x264A,
    0x264B, 0x264C, 0x264D, 0x264E, 0x264F, 0x2650, 0x2651, 0x2652, 0x2653, 0x1F670, 0x1F675,
    0x26AB, 0x1F53E, 0x25FC, 0x1F78F, 0x1F790, 0x2751, 0x2752, 0x1F79F, 0x29EB, 0x25C6, 0x2756,
    0x2B29, 0x2327, 0x2BB9, 0x2318, 0x1F3F5, 0x1F3F6, 0x1F676, 0x1F677, 0x25AF, 0x1F10B, 0x2780,
    0x2781, 0x2782, 0x2783, 0x2784, 0x2785, 0x2786, 0x2787, 0x2788, 0x2789, 0x1F10C, 0x278A,
    0x278B, 0x278C, 0x278D, 0x278E, 0x278F, 0x2790, 0x2791, 0x2792, 0x2793, 0x1F662, 0x1F660,
    0x1F661, 0x1F663, 0x1F65E, 0x1F65C, 0x1F65D, 0x1F65F, 0x2219, 0x2022, 0x2B1D, 0x2B58, 0x1F786,
    0x1F788, 0x1F78A, 0x1F78B, 0x1F53F, 0x25AA, 0x1F78E, 0x1F7C1, 0x1F7C5, 0x2605, 0x1F7CB,
    0x1F7CF, 0x1F7D3, 0x1F7D1, 0x2BD0, 0x2316, 0x2BCE, 0x2BCF, 0x2BD1, 0x272A, 0x2730, 0x1F550,
    0x1F551, 0x1F552, 0x1F553, 0x1F554, 0x1F555, 0x1F556, 0x1F557, 0x1F558, 0x1F559, 0x1F55A,
    0x1F55B, 0x2BB0, 0x2BB1, 0x2BB2, 0x2BB3, 0x2BB4, 0x2BB5, 0x2BB6, 0x2BB7, 0x1F66A, 0x1F66B,
    0x1F655, 0x1F654, 0x1F657, 0x1F656, 0x1F650, 0x1F651, 0x1F652, 0x1F653, 0x232B, 0x2326, 0x2B98,
    0x2B9A, 0x2B99, 0x2B9B, 0x2B88, 0x2B8A, 0x2B89, 0x2B8B, 0x1F868, 0x1F86A, 0x1F869, 0x1F86B,
    0x1F86C, 0x1F86D, 0x1F86F, 0x1F86E, 0x1F878, 0x1F87A, 0x1F879, 0x1F87B, 0x1F87C, 0x1F87D,
    0x1F87F, 0x1F87E, 0x21E6, 0x21E8, 0x21E7, 0x21E9, 0x2B04, 0x21F3, 0x2B01, 0x2B00, 0x2B03,
    0x2B02, 0x1F8AC, 0x1F8AD, 0x1F5F6, 0x2713, 0x1F5F7, 0x1F5F9,
];

mod diagnostics;
mod document;
mod drawings;
mod dropcap;
mod hyperlinks;
mod inspection;
mod math;
mod notes;
pub(super) mod numbering;
mod package;
mod paragraph;
mod runs;
mod sections;
mod styles;
mod symbols;
mod tables;
mod xml;

#[cfg(test)]
mod table_charge_tests;
#[cfg(test)]
mod tests;
