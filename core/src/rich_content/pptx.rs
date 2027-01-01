use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::io::{Cursor, Read, Seek, SeekFrom};
use std::path::Path;
use std::sync::Arc;

use quick_xml::events::{BytesStart, Event};
use quick_xml::name::ResolveResult;
use quick_xml::reader::NsReader;
use serde::Serialize;
use thiserror::Error;
use zip::ZipArchive;

use crate::document_security::{
    contained, expansion_ceiling, validate_presentation_ooxml, BoundedEntryReader, PackageManifest,
    ProcessingLimits, SafetyCode, SafetyError, SelectedXml, WorkControl,
};

use super::{
    AutoFit, BitmapFill, BitmapMode, BitmapTile, Bullet, CanvasRect, CanvasSize, CellBorders,
    CellSpan, Diagnostic, DiagnosticAction, DiagnosticLocation, EmbeddedMedia, FidelityImpact,
    GradientFill, GradientFocus, GradientPathKind, GradientShape, GradientStop, HatchFill, Image,
    ListItem, MediaId, Metadata, ObjectContent, ObjectDetail, ObjectFrame, Paragraph,
    ParagraphAlignment, ParagraphSpacing, ParagraphStyle, PathCommand, PathPoint, PictureCrop,
    Presentation, PresetGeometry, RgbColor, Run, RunDetail, ShapeContent, ShapeFill, ShapeGeometry,
    ShapePath, ShapeStroke, SimpleTable, Slide, SlideElement, SlideLayout, SlideLayoutRef,
    SlideMaster, SlideObject, SlideParagraph, Spacing, TabAlignment, TabStop, TableCell,
    TableDetail, TableRow, TextAnchor, TextBody, TextDirection, TextInsets, TextStyle, Theme,
    UnsupportedKind, UnsupportedObject, FULL_CROP_THOUSANDTHS, FULL_GRADIENT_THOUSANDTHS,
    FULL_TURN_60000THS, MAX_BASELINE_THOUSANDTHS, MAX_GRADIENT_STOPS, MAX_PATH_COMMANDS,
    MAX_PATH_COORDINATE, MAX_PATH_EXTENT, MAX_PATH_POINTS, MAX_SPACING_PERCENT_THOUSANDTHS,
    MAX_SPACING_POINT_HUNDREDTHS, MAX_TABLE_BORDER_EMU, MAX_TABLE_EXTENT_EMU, MAX_TABLE_SPANS,
    MAX_TAB_POSITION_EMU, MAX_TAB_STOPS, MAX_TEXT_INSET_EMU, MAX_TILE_EXTENT_EMU,
    MIN_TILE_EXTENT_EMU,
};

use self::bitmaps::blip_fill_node;
use self::geometry::custom_path;
use self::inherited::Decoration;
pub(crate) use self::inherited::INHERITED_SHAPES;
pub(crate) use self::inspection::summarize_presentation;
pub use self::inspection::{PresentationInspection, UnsupportedObjectCount};
pub(crate) use self::package::Diagnostics;
use self::package::*;
use self::shapes::*;
use self::styles::*;
use self::table_style::*;
use self::tables::*;
use self::xml::*;

const MAX_SLIDES: usize = 10_000;
const MAX_TREE_NODES: u64 = 4_000_000;
const MAX_FILLED_CELLS: u64 = 100_000;
const MAX_RETAINED_MEDIA_BYTES: u64 = 256 * 1024 * 1024;
const MAX_DIAGNOSTICS: usize = 1_024;
const MAX_GROUP_DEPTH: usize = 16;
const MAX_STYLED_TEXT_BYTES: u64 = 256 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PptxImportReport {
    pub presentation: Presentation,
}

#[derive(Debug, Error)]
pub enum PptxReadError {
    #[error("Could not read '{path}': {source}")]
    Io {
        path: String,
        #[source]
        source: std::io::Error,
    },
    #[error("'{path}' cannot be read as PPTX ({code} at {stage}): {message}")]
    Refused {
        path: String,
        code: &'static str,
        stage: &'static str,
        message: String,
    },
}

impl PptxReadError {
    pub const fn kind(&self) -> &'static str {
        match self {
            Self::Io { .. } => "io",
            Self::Refused { code, .. } => code,
        }
    }
}

pub fn read_pptx(input: &Path) -> Result<PptxImportReport, PptxReadError> {
    read_pptx_with_control(input, &WorkControl::default(), true)
}

pub fn inspect_pptx(input: &Path) -> Result<PresentationInspection, PptxReadError> {
    let report = read_pptx_with_control(input, &WorkControl::default(), false)?;
    Ok(summarize_presentation(&report.presentation))
}

pub(crate) fn read_pptx_with_control(
    input: &Path,
    control: &WorkControl,
    retain_media: bool,
) -> Result<PptxImportReport, PptxReadError> {
    let path = input.display().to_string();
    let io = |source| PptxReadError::Io {
        path: path.clone(),
        source,
    };
    let refused = |error: SafetyError| PptxReadError::Refused {
        path: path.clone(),
        code: error.code().as_str(),
        stage: error.stage(),
        message: error.detail().to_owned(),
    };
    let mut file = File::open(input).map_err(io)?;
    let input_len = file.metadata().map_err(io)?.len();
    let mut signature = [0u8; 8];
    let signature_len = file.read(&mut signature).map_err(io)?;
    if signature[..signature_len] == [0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1] {
        return Err(refused(SafetyError::new(
            SafetyCode::Encrypted,
            "pptx-package",
            "encrypted or password-protected presentations are refused",
        )));
    }
    file.seek(SeekFrom::Start(0)).map_err(io)?;
    let limits = ProcessingLimits::default();
    let manifest = validate_presentation_ooxml(&mut file, &limits, control).map_err(refused)?;
    file.seek(SeekFrom::Start(0)).map_err(io)?;
    let archive = ZipArchive::new(file).map_err(|error| {
        refused(SafetyError::new(
            SafetyCode::Malformed,
            "pptx-package",
            error.to_string(),
        ))
    })?;
    let mut package = Package {
        archive,
        relationships: Relationships::from_manifest(&manifest),
        manifest,
        input_len,
        limits,
        actual_read: 0,
        selected: SelectedXml::of_office_package(),
        budget: ReadBudget::default(),
        retain_media,
    };
    let presentation = contained("pptx-semantic-parser", control, || {
        read_presentation(&mut package, control)
    })
    .map_err(refused)?;
    presentation.validate().map_err(|error| {
        refused(SafetyError::new(
            SafetyCode::Malformed,
            "pptx-model",
            format!("PPTX subset produced an invalid presentation model: {error:?}"),
        ))
    })?;
    Ok(PptxImportReport { presentation })
}

fn read_presentation(
    package: &mut Package,
    control: &WorkControl,
) -> Result<Presentation, SafetyError> {
    let main = package.relationships.main_part()?;
    let content_types = package.tree("[Content_Types].xml", control)?;
    validate_identity(&content_types, &main)?;
    let root = package.tree(&main, control)?;
    if root.name != "presentation" {
        return Err(malformed(
            &main,
            "main part is not a PresentationML presentation",
        ));
    }
    let metadata = if package.manifest.entries().contains("docProps/core.xml") {
        parse_metadata(&package.tree("docProps/core.xml", control)?)
    } else {
        Metadata::default()
    };
    let slide_size = root.child("sldSz").and_then(|size| {
        Some(CanvasSize {
            width_emu: size.int("cx").filter(|value| *value > 0)?,
            height_emu: size.int("cy").filter(|value| *value > 0)?,
        })
    });
    let mut deck = Deck::new(slide_size, root.child("defaultTextStyle"));
    deck.first_slide_number = root.int("firstSlideNum").unwrap_or(1);
    if let Some(part) = package.relationships.first_of(&main, "tableStyles") {
        if package.manifest.entries().contains(part.as_str()) {
            deck.table_styles = Arc::new(table_styles(&package.tree(&part, control)?)?);
        }
    }
    for id in root
        .child("sldMasterIdLst")
        .into_iter()
        .flat_map(|list| list.all("sldMasterId"))
        .filter_map(|entry| entry.relationship("id"))
    {
        let part = package
            .relationships
            .local_target(&main, id, "slideMaster")?;
        deck.read_master(package, &part, control)?;
    }
    let slide_parts = root
        .child("sldIdLst")
        .into_iter()
        .flat_map(|list| list.all("sldId"))
        .filter_map(|entry| entry.relationship("id"))
        .map(|id| package.relationships.local_target(&main, id, "slide"))
        .collect::<Result<Vec<_>, _>>()?;
    if slide_parts.len() > MAX_SLIDES {
        return Err(SafetyError::limit(
            "pptx-model",
            "slides",
            slide_parts.len() as u64,
            MAX_SLIDES as u64,
        ));
    }
    let mut slides = Vec::new();
    for (index, part) in slide_parts.iter().enumerate() {
        let number = u32::try_from(index + 1).unwrap_or(u32::MAX);
        let slide = deck.read_slide(package, part, number, control)?;
        slides.push(slide);
    }
    Ok(Presentation {
        metadata,
        media: std::mem::take(&mut deck.media),
        slides,
        diagnostics: deck.diagnostics.finish(),
        slide_size,
        masters: deck
            .masters
            .iter()
            .map(|master| master.model.clone())
            .collect(),
        themes: std::mem::take(&mut deck.themes),
    })
}

const MAIN_CONTENT_TYPES: [&str; 3] = [
    "application/vnd.openxmlformats-officedocument.presentationml.presentation.main+xml",
    "application/vnd.openxmlformats-officedocument.presentationml.slideshow.main+xml",
    "application/vnd.openxmlformats-officedocument.presentationml.template.main+xml",
];

const MACRO_CONTENT_TYPES: [&str; 4] = [
    "application/vnd.ms-powerpoint.presentation.macroEnabled.main+xml",
    "application/vnd.ms-powerpoint.slideshow.macroEnabled.main+xml",
    "application/vnd.ms-powerpoint.template.macroEnabled.main+xml",
    "application/vnd.ms-powerpoint.addin.macroEnabled.main+xml",
];

fn validate_identity(content_types: &Node, main: &str) -> Result<(), SafetyError> {
    let extension = main.rsplit_once('.').map(|(_, extension)| extension);
    let declared = content_types
        .all("Override")
        .find(|entry| {
            entry
                .attr("PartName")
                .and_then(|name| name.strip_prefix('/'))
                == Some(main)
        })
        .or_else(|| {
            content_types
                .all("Default")
                .find(|entry| entry.attr("Extension") == extension)
        })
        .and_then(|entry| entry.attr("ContentType"));
    match declared {
        Some(kind) if MAIN_CONTENT_TYPES.contains(&kind) => Ok(()),
        Some(kind) if MACRO_CONTENT_TYPES.contains(&kind) => Err(SafetyError::target(
            SafetyCode::ActiveContent,
            "pptx-identity",
            main,
            "macro-enabled presentations (.pptm, .ppsm, .potm) are refused",
        )),
        _ => Err(SafetyError::new(
            SafetyCode::Malformed,
            "pptx-identity",
            "[Content_Types].xml does not declare a PresentationML main part",
        )),
    }
}

fn parse_metadata(root: &Node) -> Metadata {
    let text = |name: &str| {
        root.child(name)
            .map(|node| node.text.trim().to_owned())
            .filter(|text| !text.is_empty())
    };
    Metadata {
        title: text("title"),
        subject: text("subject"),
        authors: text("creator").into_iter().collect(),
        keywords: text("keywords")
            .map(|keywords| {
                keywords
                    .split(',')
                    .map(str::trim)
                    .filter(|value| !value.is_empty())
                    .map(ToOwned::to_owned)
                    .collect()
            })
            .unwrap_or_default(),
        language: text("language"),
        description: text("description"),
    }
}

mod bitmaps;
mod geometry;
mod inherited;
mod inspection;
mod package;
mod shapes;
mod styles;
mod table_style;
mod tables;
mod text;
mod xml;
