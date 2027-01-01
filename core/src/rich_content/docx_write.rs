use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File};
use std::io::{Seek, SeekFrom, Write};
use std::path::Path;

use serde::Serialize;
use thiserror::Error;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, DateTime, ZipWriter};

use crate::convert::{OnExisting, TempOutput};
use crate::document_security::{
    validate_docx_ooxml, PrivateStaging, ProcessingLimits, SafetyCode, SafetyError, WorkControl,
};
use crate::write::first_failure::FirstFailure;

use super::docx::{read_docx_with_control, DocxReadError};
use super::model::{is_same_document_fragment, strip_link_scheme};
use super::{
    CanvasSize, Diagnostic, Document, DocumentBlock, DocumentSection, EmbeddedMedia, HeaderFooter,
    HeaderFooterId, HeaderFooterSet, HeadingLevel, Image, Link, MediaId, Paragraph,
    ParagraphAlignment, ParagraphStyle, Run, SimpleTable, TableCell, TextDirection, TextStyle,
};

macro_rules! push {
    ($destination:expr, $($argument:tt)*) => {
        std::fmt::Write::write_fmt($destination, format_args!($($argument)*)).expect("writing to String cannot fail")
    };
}

mod blocks;
mod events;
mod numbering;
mod plan;
mod styles;
mod usage;
mod validate;
mod verify;
pub(in crate::rich_content) use validate::{jpeg_dimensions, png_dimensions};
pub use verify::verify_docx_structure;

pub(super) use events::{
    document_relationship_count, paragraph_xml_events, table_xml_events_outside_paragraphs,
    IMAGE_XML_EVENTS, ONE_SECTION_DOCUMENT_XML_EVENTS, PAGE_BREAK_XML_EVENTS,
};
use plan::DocxWritePlan;

const WORDPROCESSING: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
const RELATIONSHIPS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const PACKAGE_RELATIONSHIPS: &str = "http://schemas.openxmlformats.org/package/2006/relationships";
const CONTENT_TYPES: &str = "http://schemas.openxmlformats.org/package/2006/content-types";
const DRAWING: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";
const WORDPROCESSING_DRAWING: &str =
    "http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing";
const PICTURE: &str = "http://schemas.openxmlformats.org/drawingml/2006/picture";
const DOCX_MAIN_CONTENT_TYPE: &str =
    "application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml";
const MAX_MEDIA_BYTES: usize = 64 * 1024 * 1024;
const EMU_PER_TWIP: i64 = 635;
const PAGE_MARGIN_TWIPS: i64 = 1440;
const ROTATED_LABEL_EMU: i64 = 25 * 12_700;
const DEFAULT_CELL_MARGIN_TWIPS: i64 = 108;
const MIN_PAGE_TWIPS: i64 = 4 * 1440;
const MAX_PAGE_TWIPS: i64 = 22 * 1440;

#[derive(Clone, Copy)]
struct Page {
    width: i64,
    height: i64,
}

impl Page {
    const LETTER: Self = Self {
        width: 12240,
        height: 15840,
    };

    fn from_canvas(canvas: Option<CanvasSize>) -> Self {
        let twips = |emu: i64| emu / EMU_PER_TWIP;
        canvas
            .map(|canvas| Self {
                width: twips(canvas.width_emu),
                height: twips(canvas.height_emu),
            })
            .filter(|page| {
                [page.width, page.height]
                    .iter()
                    .all(|side| (MIN_PAGE_TWIPS..=MAX_PAGE_TWIPS).contains(side))
            })
            .unwrap_or(Self::LETTER)
    }

    fn text_width(self) -> i64 {
        self.width - 2 * PAGE_MARGIN_TWIPS
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DocxWriteReport {
    pub output_bytes: u64,
    pub diagnostics: Vec<Diagnostic>,
}

#[derive(Debug, Error)]
pub enum DocxWriteError {
    #[error("Could not write '{path}': {source}")]
    Io {
        path: String,
        #[source]
        source: std::io::Error,
    },
    #[error("Could not create the staged DOCX package in the temporary directory: {cause}")]
    TempUnusable { cause: String },
    #[error("DOCX output was refused ({code} at {stage}): {message}")]
    Refused {
        code: &'static str,
        stage: &'static str,
        message: String,
    },
}

impl DocxWriteError {
    pub const fn kind(&self) -> &'static str {
        match self {
            Self::Io { .. } | Self::TempUnusable { .. } => "io",
            Self::Refused { code, .. } => code,
        }
    }

    fn refused(code: &'static str, stage: &'static str, message: impl Into<String>) -> Self {
        Self::Refused {
            code,
            stage,
            message: message.into(),
        }
    }
}

pub fn write_docx(document: &Document, output: &Path) -> Result<DocxWriteReport, DocxWriteError> {
    write_docx_on_existing(
        document,
        output,
        &WorkControl::default(),
        OnExisting::Replace,
        false,
    )
}

pub(crate) fn write_docx_on_existing(
    document: &Document,
    output: &Path,
    control: &WorkControl,
    on_existing: OnExisting,
    verify: bool,
) -> Result<DocxWriteReport, DocxWriteError> {
    write_docx_with_control(document, output, control, on_existing, None, verify)
}

pub(crate) fn write_docx_with_control(
    document: &Document,
    output: &Path,
    control: &WorkControl,
    on_existing: OnExisting,
    page: Option<CanvasSize>,
    verify: bool,
) -> Result<DocxWriteReport, DocxWriteError> {
    control.checkpoint().map_err(map_safety)?;
    let plan = DocxWritePlan::new(document, Page::from_canvas(page))?;
    let staging = PrivateStaging::new().map_err(temp_unusable)?;
    let staged_path = staging.output_path("document.docx").map_err(map_safety)?;
    let staged_file =
        staging
            .create_output("document.docx")
            .map_err(|error| match error.code() {
                SafetyCode::Io => DocxWriteError::TempUnusable {
                    cause: error.detail().to_string(),
                },
                _ => map_safety(error),
            })?;

    control.checkpoint().map_err(map_safety)?;
    write_package(staged_file, &plan, control)?;
    control.checkpoint().map_err(map_safety)?;
    validate_staged_package(&staged_path, control)?;
    control.checkpoint().map_err(map_safety)?;
    if verify {
        verify::verify_staged(document, &staged_path, control)?;
        control.checkpoint().map_err(map_safety)?;
    }

    let output_bytes = fs::metadata(&staged_path)
        .map_err(|source| io_error(&staged_path, source))?
        .len();
    let temporary = TempOutput::reserve(output).map_err(|source| io_error(output, source))?;
    fs::copy(&staged_path, temporary.path()).map_err(|source| io_error(output, source))?;
    control.checkpoint().map_err(map_safety)?;
    temporary
        .commit_with(output, on_existing)
        .map_err(|error| {
            if error.is_destination_occupied() {
                io_error(output, std::io::ErrorKind::AlreadyExists.into())
            } else {
                DocxWriteError::refused("io", "atomic-output", error.to_string())
            }
        })?;

    Ok(DocxWriteReport {
        output_bytes,
        diagnostics: document.diagnostics.clone(),
    })
}

fn validate_staged_package(path: &Path, control: &WorkControl) -> Result<(), DocxWriteError> {
    let mut file = File::open(path).map_err(|source| io_error(path, source))?;
    validate_docx_ooxml(&mut file, &ProcessingLimits::default(), control).map_err(map_safety)?;
    file.seek(SeekFrom::Start(0))
        .map_err(|source| io_error(path, source))?;
    read_docx_with_control(path, control).map_err(reopen_error)?;
    Ok(())
}

fn reopen_error(error: DocxReadError) -> DocxWriteError {
    match error {
        DocxReadError::Refused {
            code: code @ ("cancelled" | "timed-out" | "limit-exceeded"),
            stage,
            message,
            ..
        } => DocxWriteError::refused(code, stage, message),
        DocxReadError::Refused { message, .. } => DocxWriteError::refused(
            "validation",
            "reopen",
            format!(
                "the generated package could not be reopened through the DOCX subset: {message}"
            ),
        ),
        DocxReadError::Io { source, .. } => {
            DocxWriteError::refused("io", "reopen", source.to_string())
        }
    }
}

fn write_package(
    file: File,
    plan: &DocxWritePlan<'_>,
    control: &WorkControl,
) -> Result<(), DocxWriteError> {
    let mut sink = FirstFailure::uncancellable(file);
    write_through(&mut sink, plan, control)?;
    sink.inner().sync_all().map_err(temp_unusable)
}

fn write_through<W: Write + Seek>(
    sink: &mut FirstFailure<'_, W>,
    plan: &DocxWritePlan<'_>,
    control: &WorkControl,
) -> Result<(), DocxWriteError> {
    let built = write_parts(sink, plan, control);
    if let Some(source) = sink.take_failure() {
        return Err(temp_unusable(source));
    }
    built
}

fn write_parts(
    sink: &mut (impl Write + Seek),
    plan: &DocxWritePlan<'_>,
    control: &WorkControl,
) -> Result<(), DocxWriteError> {
    let mut zip = ZipWriter::new(sink);
    let options = SimpleFileOptions::default()
        .compression_method(CompressionMethod::Deflated)
        .last_modified_time(DateTime::default())
        .unix_permissions(0o644)
        .system(zip::System::Unix);

    let mut write = |name: &str, bytes: &[u8]| write_part(&mut zip, name, bytes, options, control);

    write("[Content_Types].xml", &plan.content_types_xml()?)?;
    write("_rels/.rels", &plan.root_relationships_xml())?;
    write("docProps/core.xml", &plan.core_properties_xml()?)?;
    write("docProps/app.xml", APP_PROPERTIES)?;
    write("word/document.xml", &plan.document_xml(control)?)?;
    write(
        "word/_rels/document.xml.rels",
        &plan.document_relationships_xml(),
    )?;
    write("word/styles.xml", &plan.styles.xml()?)?;
    if !plan.numbering.is_empty() {
        write("word/numbering.xml", &plan.numbering.xml())?;
    }
    for part in plan.header_footer_parts.values() {
        write(&part.part, &plan.header_footer_xml(&part.id, control)?)?;
    }
    for part in plan.media_parts.values() {
        write(&part.part, &part.media.bytes)?;
    }

    control.checkpoint().map_err(map_safety)?;
    zip.finish().map_err(zip_error)?.flush().map_err(package_io)
}

fn write_part<W: Write + Seek>(
    zip: &mut ZipWriter<W>,
    name: &str,
    bytes: &[u8],
    options: SimpleFileOptions,
    control: &WorkControl,
) -> Result<(), DocxWriteError> {
    control.checkpoint().map_err(map_safety)?;
    zip.start_file(name, options).map_err(zip_error)?;
    for chunk in bytes.chunks(64 * 1024) {
        control.checkpoint().map_err(map_safety)?;
        zip.write_all(chunk).map_err(package_io)?;
    }
    Ok(())
}

fn zip_error(error: zip::result::ZipError) -> DocxWriteError {
    DocxWriteError::refused("io", "package-write", error.to_string())
}

fn temp_unusable(source: std::io::Error) -> DocxWriteError {
    DocxWriteError::TempUnusable {
        cause: crate::error::cause_text(&source),
    }
}

fn package_io(error: std::io::Error) -> DocxWriteError {
    DocxWriteError::refused("io", "package-write", error.to_string())
}

fn io_error(path: &Path, source: std::io::Error) -> DocxWriteError {
    DocxWriteError::Io {
        path: path.display().to_string(),
        source,
    }
}

fn map_safety(error: SafetyError) -> DocxWriteError {
    DocxWriteError::refused(error.code().as_str(), error.stage(), error.detail())
}

fn xml_escape(value: &str) -> String {
    value
        .chars()
        .flat_map(|character| match character {
            '&' => "&amp;".chars().collect::<Vec<_>>(),
            '<' => "&lt;".chars().collect::<Vec<_>>(),
            '>' => "&gt;".chars().collect::<Vec<_>>(),
            '\"' => "&quot;".chars().collect::<Vec<_>>(),
            '\'' => "&apos;".chars().collect::<Vec<_>>(),
            other => vec![other],
        })
        .collect()
}

fn optional_text(xml: &mut String, element: &str, value: Option<&str>) {
    if let Some(value) = value.filter(|value| !value.is_empty()) {
        push!(xml, "<{element}>{}</{element}>", xml_escape(value));
    }
}

fn unsupported(construct: impl Into<String>, message: impl Into<String>) -> DocxWriteError {
    let construct = construct.into();
    DocxWriteError::refused(
        "unsupported-content",
        "capability-check",
        format!("{construct}: {}", message.into()),
    )
}

fn internal_error(message: &'static str) -> DocxWriteError {
    DocxWriteError::refused("validation", "writer-plan", message)
}

const XML_DECLARATION: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>";
const APP_PROPERTIES: &[u8] = br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Properties xmlns="http://schemas.openxmlformats.org/officeDocument/2006/extended-properties"><Application>Iqleb</Application></Properties>"#;

#[cfg(test)]
mod reopen_tests;
#[cfg(test)]
mod tests;
