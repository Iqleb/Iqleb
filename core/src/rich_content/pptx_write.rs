use std::fs::{self, File};
use std::io::{Seek, SeekFrom, Write};
use std::path::Path;

use serde::Serialize;
use thiserror::Error;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, DateTime, ZipWriter};

use crate::convert::{OnExisting, TempOutput};
use crate::document_security::{
    validate_presentation_ooxml, PrivateStaging, ProcessingLimits, SafetyCode, SafetyError,
    WorkControl,
};
use crate::write::first_failure::FirstFailure;

use super::pptx::read_pptx_with_control;
use super::{Diagnostic, Presentation};

macro_rules! push {
    ($destination:expr, $($argument:tt)*) => {
        std::fmt::Write::write_fmt($destination, format_args!($($argument)*)).expect("writing to String cannot fail")
    };
}

mod geometry;
mod package;
mod plan;
mod slide;
mod text;

use self::plan::Plan;

pub const MAX_PPTX_WRITE_SLIDES: usize = 5_000;
pub const MAX_PPTX_WRITE_OBJECTS_PER_SLIDE: usize = 20_000;
pub const MAX_PPTX_WRITE_BYTES: u64 = 512 * 1024 * 1024;
const MAX_PPTX_WRITE_PART_BYTES: usize = 64 * 1024 * 1024;
const MAX_PPTX_WRITE_UNCOMPRESSED_BYTES: u64 = 1024 * 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PptxWriteLimits {
    pub slides: usize,
    pub objects_per_slide: usize,
    pub output_bytes: u64,
}

impl Default for PptxWriteLimits {
    fn default() -> Self {
        Self {
            slides: MAX_PPTX_WRITE_SLIDES,
            objects_per_slide: MAX_PPTX_WRITE_OBJECTS_PER_SLIDE,
            output_bytes: MAX_PPTX_WRITE_BYTES,
        }
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PptxWriteReport {
    pub output_bytes: u64,
    pub slides: usize,
    pub objects: usize,
    pub diagnostics: Vec<Diagnostic>,
}

#[derive(Debug, Error)]
pub enum PptxWriteError {
    #[error("Could not write '{path}': {source}")]
    Io {
        path: String,
        #[source]
        source: std::io::Error,
    },
    #[error("Could not create the staged PPTX package in the temporary directory: {cause}")]
    TempUnusable { cause: String },
    #[error("PPTX output was refused ({code} at {stage}): {message}")]
    Refused {
        code: &'static str,
        stage: &'static str,
        message: String,
    },
}

impl PptxWriteError {
    pub const fn kind(&self) -> &'static str {
        match self {
            Self::Io { .. } | Self::TempUnusable { .. } => "io",
            Self::Refused { code, .. } => code,
        }
    }

    pub(super) fn refused(
        code: &'static str,
        stage: &'static str,
        message: impl Into<String>,
    ) -> Self {
        Self::Refused {
            code,
            stage,
            message: message.into(),
        }
    }
}

pub fn write_pptx(
    presentation: &Presentation,
    output: &Path,
) -> Result<PptxWriteReport, PptxWriteError> {
    write_pptx_with_control(
        presentation,
        output,
        &WorkControl::default(),
        OnExisting::Replace,
        &PptxWriteLimits::default(),
        &mut |_| {},
    )
}

pub(crate) fn write_pptx_with_control(
    presentation: &Presentation,
    output: &Path,
    control: &WorkControl,
    on_existing: OnExisting,
    limits: &PptxWriteLimits,
    slide_written: &mut dyn FnMut(usize),
) -> Result<PptxWriteReport, PptxWriteError> {
    control.checkpoint().map_err(map_safety)?;
    let mut plan = Plan::new(presentation, limits)?;
    let staging = PrivateStaging::new().map_err(temp_unusable)?;
    let staged_path = staging.output_path("deck.pptx").map_err(map_safety)?;
    let staged_file = staging
        .create_output("deck.pptx")
        .map_err(|error| match error.code() {
            SafetyCode::Io => PptxWriteError::TempUnusable {
                cause: error.detail().to_string(),
            },
            _ => map_safety(error),
        })?;

    write_package(staged_file, &mut plan, control, slide_written)?;
    control.checkpoint().map_err(map_safety)?;
    let output_bytes = fs::metadata(&staged_path)
        .map_err(|source| io_error(&staged_path, source))?
        .len();
    if output_bytes > limits.output_bytes {
        return Err(PptxWriteError::refused(
            "limit-exceeded",
            "pptx-output",
            format!(
                "the PPTX package is {output_bytes} bytes, over the {} byte output limit",
                limits.output_bytes
            ),
        ));
    }
    validate_staged_package(&staged_path, &plan, control)?;
    control.checkpoint().map_err(map_safety)?;

    let temporary = TempOutput::reserve(output).map_err(|source| io_error(output, source))?;
    fs::copy(&staged_path, temporary.path()).map_err(|source| io_error(output, source))?;
    control.checkpoint().map_err(map_safety)?;
    temporary
        .commit_with(output, on_existing)
        .map_err(|error| {
            if error.is_destination_occupied() {
                io_error(output, std::io::ErrorKind::AlreadyExists.into())
            } else {
                PptxWriteError::refused("io", "atomic-output", error.to_string())
            }
        })?;

    Ok(PptxWriteReport {
        output_bytes,
        slides: presentation.slides.len(),
        objects: plan.objects,
        diagnostics: plan.into_diagnostics(presentation),
    })
}

fn validate_staged_package(
    path: &Path,
    plan: &Plan<'_>,
    control: &WorkControl,
) -> Result<(), PptxWriteError> {
    let mut file = File::open(path).map_err(|source| io_error(path, source))?;
    validate_presentation_ooxml(&mut file, &ProcessingLimits::default(), control)
        .map_err(map_safety)?;
    file.seek(SeekFrom::Start(0))
        .map_err(|source| io_error(path, source))?;
    let reopened = read_pptx_with_control(path, control, false).map_err(|error| match error {
        super::PptxReadError::Refused {
            code: code @ ("cancelled" | "timed-out" | "limit-exceeded"),
            stage,
            message,
            ..
        } => PptxWriteError::refused(code, stage, message),
        super::PptxReadError::Refused { message, .. } => PptxWriteError::refused(
            "validation",
            "reopen",
            format!(
                "the generated package could not be reopened through the PPTX subset: {message}"
            ),
        ),
        super::PptxReadError::Io { source, .. } => {
            PptxWriteError::refused("io", "reopen", source.to_string())
        }
    })?;
    plan.check_reopened(&reopened.presentation)
}

fn write_package(
    file: File,
    plan: &mut Plan<'_>,
    control: &WorkControl,
    slide_written: &mut dyn FnMut(usize),
) -> Result<(), PptxWriteError> {
    let mut sink = FirstFailure::uncancellable(file);
    let built = write_parts(&mut sink, plan, control, slide_written);
    if let Some(source) = sink.take_failure() {
        return Err(temp_unusable(source));
    }
    built?;
    sink.inner().sync_all().map_err(temp_unusable)
}

struct PartWriter<'a, W: Write + Seek> {
    zip: ZipWriter<&'a mut W>,
    options: SimpleFileOptions,
    control: &'a WorkControl,
    uncompressed: u64,
}

impl<W: Write + Seek> PartWriter<'_, W> {
    fn part(&mut self, name: &str, bytes: &[u8]) -> Result<(), PptxWriteError> {
        self.control.checkpoint().map_err(map_safety)?;
        if bytes.len() > MAX_PPTX_WRITE_PART_BYTES {
            return Err(PptxWriteError::refused(
                "limit-exceeded",
                "pptx-output",
                format!("the part {name} is larger than {MAX_PPTX_WRITE_PART_BYTES} bytes"),
            ));
        }
        self.uncompressed = self.uncompressed.saturating_add(bytes.len() as u64);
        if self.uncompressed > MAX_PPTX_WRITE_UNCOMPRESSED_BYTES {
            return Err(PptxWriteError::refused(
                "limit-exceeded",
                "pptx-output",
                "the PPTX parts together are over the 1 GiB expansion limit",
            ));
        }
        self.zip
            .start_file(name, self.options)
            .map_err(|error| PptxWriteError::refused("io", "package-write", error.to_string()))?;
        for chunk in bytes.chunks(64 * 1024) {
            self.control.checkpoint().map_err(map_safety)?;
            self.zip.write_all(chunk).map_err(package_io)?;
        }
        Ok(())
    }
}

fn write_parts<W: Write + Seek>(
    sink: &mut W,
    plan: &mut Plan<'_>,
    control: &WorkControl,
    slide_written: &mut dyn FnMut(usize),
) -> Result<(), PptxWriteError> {
    let mut writer = PartWriter {
        zip: ZipWriter::new(sink),
        options: SimpleFileOptions::default()
            .compression_method(CompressionMethod::Deflated)
            .last_modified_time(DateTime::default())
            .unix_permissions(0o644)
            .system(zip::System::Unix),
        control,
        uncompressed: 0,
    };

    writer.part(
        "[Content_Types].xml",
        package::content_types(plan).as_bytes(),
    )?;
    writer.part("_rels/.rels", package::root_relationships().as_bytes())?;
    writer.part(
        "docProps/core.xml",
        package::core_properties(plan).as_bytes(),
    )?;
    writer.part("docProps/app.xml", package::APP_PROPERTIES.as_bytes())?;
    writer.part(
        "ppt/presentation.xml",
        package::presentation(plan).as_bytes(),
    )?;
    writer.part(
        "ppt/_rels/presentation.xml.rels",
        package::presentation_relationships(plan).as_bytes(),
    )?;
    for (index, master) in plan.masters.iter().enumerate() {
        let number = index + 1;
        writer.part(
            &format!("ppt/slideMasters/slideMaster{number}.xml"),
            package::master(plan, index).as_bytes(),
        )?;
        writer.part(
            &format!("ppt/slideMasters/_rels/slideMaster{number}.xml.rels"),
            package::master_relationships(plan, index).as_bytes(),
        )?;
        writer.part(
            &format!("ppt/theme/theme{number}.xml"),
            package::theme(plan, index).as_bytes(),
        )?;
        for layout in 0..master.layouts.len() {
            let part = plan.layout_number(index, layout);
            writer.part(
                &format!("ppt/slideLayouts/slideLayout{part}.xml"),
                package::layout(plan, index, layout).as_bytes(),
            )?;
            writer.part(
                &format!("ppt/slideLayouts/_rels/slideLayout{part}.xml.rels"),
                package::layout_relationships(number).as_bytes(),
            )?;
        }
    }
    for index in 0..plan.presentation.slides.len() {
        control.checkpoint().map_err(map_safety)?;
        let written = slide::write_slide(plan, index)?;
        let number = index + 1;
        writer.part(
            &format!("ppt/slides/slide{number}.xml"),
            written.xml.as_bytes(),
        )?;
        writer.part(
            &format!("ppt/slides/_rels/slide{number}.xml.rels"),
            written.relationships.as_bytes(),
        )?;
        slide_written(number);
    }
    for (part, media) in plan.media_parts() {
        writer.part(part, &media.bytes)?;
    }

    control.checkpoint().map_err(map_safety)?;
    writer
        .zip
        .finish()
        .map_err(|error| PptxWriteError::refused("io", "package-write", error.to_string()))?
        .flush()
        .map_err(package_io)
}

fn temp_unusable(source: std::io::Error) -> PptxWriteError {
    PptxWriteError::TempUnusable {
        cause: crate::error::cause_text(&source),
    }
}

fn package_io(error: std::io::Error) -> PptxWriteError {
    PptxWriteError::refused("io", "package-write", error.to_string())
}

fn io_error(path: &Path, source: std::io::Error) -> PptxWriteError {
    PptxWriteError::Io {
        path: path.display().to_string(),
        source,
    }
}

fn map_safety(error: SafetyError) -> PptxWriteError {
    PptxWriteError::refused(error.code().as_str(), error.stage(), error.detail())
}

fn xml_escape(value: &str) -> String {
    let mut escaped = String::new();
    for character in value.chars() {
        match character {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\'' => escaped.push_str("&apos;"),
            '\t' | '\n' | '\r' => escaped.push(character),
            character if (character as u32) < 0x20 => {}
            '\u{FFFE}' | '\u{FFFF}' => {}
            character => escaped.push(character),
        }
    }
    escaped
}

const XML_DECLARATION: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>";
