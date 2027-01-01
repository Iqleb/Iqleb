use std::fs::OpenOptions;
use std::io::{BufWriter, Write};
use std::path::Path;

use super::entry::plain_report;
use super::{
    check_output_compression, check_output_is_not_input, output_len, preflight_output_directory,
    ConvertOptions, ConvertReport, DocumentConversionFidelity, DocumentConversionReport,
    OnExisting, TempOutput,
};
use crate::cancel::{self, ConversionCancellation};
use crate::document_security::WorkControl;
use crate::format::{InputFormat, OutputFormat};
use crate::image_pdf::PdfPageSize;
use crate::progress::Progress;
use crate::rich_content::{
    read_odp_with_control, read_pptx_with_control, OdpReadError, PptxReadError, Presentation,
};
use crate::slide_render::{layout, RenderError, RenderLimits, RenderReport};
use crate::{IqlebError, Note, NoteDetail, NoteKind, Ours};

const DOCUMENT_STAGE: &str = "slide-render";

pub(super) fn convert_presentation_to_pdf(
    input: &Path,
    output: &Path,
    format: InputFormat,
    options: &ConvertOptions,
    on_existing: OnExisting,
    cancellation: &ConversionCancellation,
    progress: &mut dyn FnMut(Progress),
) -> Result<ConvertReport, IqlebError> {
    if options.to != OutputFormat::Pdf {
        return Err(IqlebError::UnsupportedConversion {
            from: format,
            to: options.to,
        });
    }
    if options.verify_values {
        return Err(IqlebError::write_output_refused(
            output,
            "verification is not available for PDF output",
        ));
    }
    if options.pdf.page_size() != PdfPageSize::Original || options.pdf.margin_mm() != 0 {
        return Err(IqlebError::write_output_refused(
            output,
            "a page size and a margin do not apply to a deck: each page is the size of its slide",
        ));
    }
    check_output_compression(output, options.to)?;
    check_output_is_not_input(input, output, format)?;
    let input_bytes = std::fs::metadata(input)
        .map_err(|e| IqlebError::io(input, e))?
        .len();
    preflight_output_directory(output)?;
    cancellation.checkpoint(input, cancel::DISCOVERY)?;
    let control = WorkControl::with_default_deadline(cancellation.token().clone());
    let presentation = read_deck(input, format, &control)?;
    cancellation.checkpoint(input, cancel::PLANNING)?;
    let scene = layout(&presentation, &RenderLimits::default(), cancellation)
        .map_err(|e| render_error(input, output, e))?;
    let slides = scene.pages.len();
    let report_progress = |done: usize| Progress {
        rows: done as u64,
        bytes_read: None,
        total_bytes: input_bytes,
        total_rows: Some(slides as u64),
    };
    progress(report_progress(0));
    let temp = TempOutput::reserve(output).map_err(|e| IqlebError::write_error(output, e))?;
    let file = OpenOptions::new()
        .write(true)
        .open(temp.path())
        .map_err(|e| IqlebError::write_foreign(output, e))?;
    let mut sink = scene
        .write_pdf_with_progress(BufWriter::new(file), cancellation, &mut |done| {
            progress(report_progress(done));
        })
        .map_err(|e| render_error(input, output, e))?;
    sink.flush()
        .map_err(|e| IqlebError::write_foreign(output, e))?;
    drop(sink);
    let notes = crate::note::settle(report_notes(&scene.report, "PDF"));
    if options.fail_on_loss {
        crate::note::refuse_loss(&notes, output)?;
    }
    cancellation.checkpoint(output, cancel::COMMIT)?;
    temp.commit_with(output, on_existing)?;
    let output_bytes = output_len(output)?;
    Ok(ConvertReport {
        rows: slides as u64,
        document: Some(DocumentConversionReport {
            pages: Some(slides),
            fallback_pages: 0,
            fidelity: DocumentConversionFidelity::SlidePages,
            diagnostics: Vec::new(),
        }),
        ..plain_report(input_bytes, output_bytes, notes)
    })
}

pub(crate) fn read_deck(
    input: &Path,
    format: InputFormat,
    control: &WorkControl,
) -> Result<Presentation, IqlebError> {
    match format {
        InputFormat::Odp => read_odp_with_control(input, control)
            .map(|report| report.presentation)
            .map_err(|error| odp_read_error(input, error)),
        _ => read_pptx_with_control(input, control, true)
            .map(|report| report.presentation)
            .map_err(|error| read_error(input, error)),
    }
}

pub(crate) fn odp_read_error(input: &Path, error: OdpReadError) -> IqlebError {
    match error {
        OdpReadError::Io { path, source } => IqlebError::Io { path, source },
        OdpReadError::Refused {
            code: "cancelled", ..
        } => cancel::cancelled(input, cancel::DECODE),
        OdpReadError::Refused {
            path,
            code,
            stage,
            message,
        } => IqlebError::DocumentRefused {
            path,
            code,
            stage,
            message,
        },
    }
}

pub(crate) fn read_error(input: &Path, error: PptxReadError) -> IqlebError {
    match error {
        PptxReadError::Io { path, source } => IqlebError::Io { path, source },
        PptxReadError::Refused {
            code: "cancelled", ..
        } => cancel::cancelled(input, cancel::DECODE),
        PptxReadError::Refused {
            path,
            code,
            stage,
            message,
        } => IqlebError::DocumentRefused {
            path,
            code,
            stage,
            message,
        },
    }
}

pub(crate) fn render_error(input: &Path, output: &Path, error: RenderError) -> IqlebError {
    match error {
        RenderError::Cancelled => cancel::cancelled(output, cancel::ENCODE),
        RenderError::Limit {
            what: "output bytes",
            ..
        } => IqlebError::write_ours(output, Ours::PdfOutputTooLarge),
        RenderError::Output(message) => IqlebError::write_foreign(output, message),
        RenderError::OutputOwn(message) => IqlebError::write_output_refused(output, &message),
        other => IqlebError::DocumentRefused {
            path: input.display().to_string(),
            code: other.kind(),
            stage: DOCUMENT_STAGE,
            message: other.to_string(),
        },
    }
}

pub(super) fn slide_list(slides: &[usize]) -> String {
    let numbers: Vec<String> = slides.iter().map(ToString::to_string).collect();
    format!(
        "{} {}",
        if slides.len() == 1 { "slide" } else { "slides" },
        numbers.join(", ")
    )
}

fn counted(kind: NoteKind, count: usize) -> NoteDetail {
    NoteDetail {
        count: Some(count as u64),
        ..NoteDetail::new(kind)
    }
}

pub(crate) fn report_notes(report: &RenderReport, medium: &str) -> Vec<Note> {
    let mut notes = Vec::new();
    if !report.unsupported.is_empty() {
        let listed: Vec<String> = report
            .unsupported
            .iter()
            .map(|(kind, slides)| format!("{kind} on {}", slide_list(slides)))
            .collect();
        notes.push(Note::new(
            format!(
                "Objects Iqleb cannot draw were replaced by a grey placeholder with their kind as its label: {}.",
                listed.join("; ")
            ),
            counted(NoteKind::SlideObjectsUnsupported, report.unsupported.len()),
        ));
    }
    let mut not_drawn: Vec<String> = report
        .downgrades
        .iter()
        .map(|(feature, slides)| format!("{feature} on {}", slide_list(slides)))
        .collect();
    if !report.animation_slides.is_empty() {
        not_drawn.push(format!(
            "animations on {}",
            slide_list(&report.animation_slides)
        ));
    }
    if !report.transition_slides.is_empty() {
        not_drawn.push(format!(
            "transitions on {}",
            slide_list(&report.transition_slides)
        ));
    }
    if report.slides_with_notes > 0 {
        not_drawn.push(format!(
            "speaker notes of {}",
            crate::read::dimensions::group_digits(report.slides_with_notes as u64)
                + if report.slides_with_notes == 1 {
                    " slide"
                } else {
                    " slides"
                }
        ));
    }
    if !not_drawn.is_empty() {
        notes.push(Note::new(
            format!("Not drawn in the {medium}: {}.", not_drawn.join("; ")),
            counted(NoteKind::SlideContentNotDrawn, not_drawn.len()),
        ));
    }
    if !report.substitutions.is_empty() {
        let listed: Vec<String> = report
            .substitutions
            .iter()
            .map(|entry| {
                format!(
                    "{} drawn as {} on {}",
                    entry.requested,
                    entry.used,
                    slide_list(&entry.slides)
                )
            })
            .collect();
        notes.push(Note::new(
            format!(
                "Deck fonts are replaced by the bundled fonts, so line breaks can differ: {}.",
                listed.join("; ")
            ),
            counted(NoteKind::SlideFontsSubstituted, report.substitutions.len()),
        ));
    }
    if !report.hidden_slides.is_empty() {
        notes.push(Note::new(
            format!(
                "Hidden slides are included as authored: {}.",
                slide_list(&report.hidden_slides)
            ),
            counted(NoteKind::HiddenSlidesIncluded, report.hidden_slides.len()),
        ));
    }
    if report.missing_glyphs.count > 0 {
        let listed: Vec<String> = report
            .missing_glyphs
            .first
            .iter()
            .map(|(c, slide)| format!("U+{:04X} on slide {slide}", u32::from(*c)))
            .collect();
        let count = report.missing_glyphs.count;
        let more = if count > listed.len() as u64 {
            format!("; the first {} are", listed.len())
        } else {
            String::new()
        };
        notes.push(Note::new(
            format!(
                "{} {} no glyph in the bundled fonts and {} as a box{more}: {}.",
                crate::read::dimensions::group_digits(count),
                if count == 1 {
                    "character has"
                } else {
                    "characters have"
                },
                if count == 1 { "prints" } else { "print" },
                listed.join(", ")
            ),
            NoteDetail {
                count: Some(count),
                ..NoteDetail::new(NoteKind::MissingGlyphs)
            },
        ));
    }
    notes
}
