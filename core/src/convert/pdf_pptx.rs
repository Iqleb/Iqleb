use std::path::Path;

use crate::cancel::{self, ConversionCancellation};
use crate::document_security::WorkControl;
use crate::format::OutputFormat;
use crate::note::split_notes;
use crate::rich_content::{
    read_pdf_for_pptx, remove_photo_details, write_pptx_with_control, PdfPptxImport,
    PdfToDocxProgress, PdfToDocxStage, PptxWriteError, PptxWriteLimits,
};
use crate::{IqlebError, Note, NoteDetail, NoteKind, Ours};

use super::document_errors::map_pdf_to_docx_error;
use super::{
    check_output_compression, preflight_output_directory, resolves_to_same_file, ConvertReport,
    DocumentConversionFidelity, DocumentConversionReport, OnExisting,
};

pub(super) fn run_pdf_to_pptx(
    input: &Path,
    output: &Path,
    on_existing: OnExisting,
    fail_on_loss: bool,
    strip_metadata: bool,
    cancellation: &ConversionCancellation,
    mut progress: impl FnMut(PdfToDocxProgress),
) -> Result<ConvertReport, IqlebError> {
    check_output_compression(output, OutputFormat::Pptx)?;
    if resolves_to_same_file(input, output) {
        return Err(IqlebError::OutputIsInput {
            path: input.display().to_string(),
        });
    }
    preflight_output_directory(output)?;
    let mut imported = read_pdf_for_pptx(input, cancellation, |snapshot| {
        progress(PdfToDocxProgress {
            total_pages: snapshot.total_pages.map(|total| total * 2),
            ..snapshot
        });
    })
    .map_err(|error| map_pdf_to_docx_error(input, output, error))?;
    if strip_metadata {
        remove_photo_details(&mut imported.presentation.media);
    }
    let notes = crate::note::settle(report_notes(&imported));
    if fail_on_loss {
        crate::note::refuse_loss(&notes, output)?;
    }
    let pages = imported.pages;
    progress(PdfToDocxProgress {
        stage: PdfToDocxStage::Writing,
        completed_pages: pages,
        total_pages: Some(pages * 2),
    });
    let control = WorkControl::with_default_deadline(cancellation.token().clone());
    let written = write_pptx_with_control(
        &imported.presentation,
        output,
        &control,
        on_existing,
        &PptxWriteLimits::default(),
        &mut |done| {
            progress(PdfToDocxProgress {
                stage: PdfToDocxStage::Writing,
                completed_pages: pages + done,
                total_pages: Some(pages * 2),
            });
        },
    )
    .map_err(|error| map_pptx_write_error(input, output, error))?;
    progress(PdfToDocxProgress {
        stage: PdfToDocxStage::Complete,
        completed_pages: pages * 2,
        total_pages: Some(pages * 2),
    });
    let (notes, note_details) = split_notes(notes);
    Ok(ConvertReport {
        sheets: Vec::new(),
        verification: None,
        image: None,
        rows: 0,
        input_bytes: imported.input_bytes,
        output_bytes: written.output_bytes,
        notes,
        note_details,
        document: Some(DocumentConversionReport {
            pages: Some(pages),
            fallback_pages: imported.scanned_pages,
            fidelity: DocumentConversionFidelity::PositionedSlides,
            diagnostics: written.diagnostics,
        }),
    })
}

fn report_notes(imported: &PdfPptxImport) -> Vec<Note> {
    let mut notes = vec![Note::new(
        format!(
            "Each of the {} pages became one slide of the same size: {} text lines as positioned text boxes (sized from the line height; font names, bold, italic and RGB colours are carried, font files are not embedded), {} pictures and {} tables. No master, layout or editable structure was recovered.",
            imported.pages, imported.text_boxes, imported.pictures, imported.tables
        ),
        NoteDetail {
            count: Some(imported.pages as u64),
            ..NoteDetail::new(NoteKind::PdfSlidesPositioned)
        },
    )];
    if imported.vector_pages > 0 {
        notes.push(Note::new(
            format!(
                "Vector drawings, shadings and other painting ({} operations on {} pages) are not reproduced.",
                imported.vector_paints, imported.vector_pages
            ),
            NoteDetail {
                count: Some(imported.vector_pages as u64),
                ..NoteDetail::new(NoteKind::PdfGraphicsNotReproduced)
            },
        ));
    }
    notes
}

pub(super) fn map_pptx_write_error(
    input: &Path,
    output: &Path,
    error: PptxWriteError,
) -> IqlebError {
    match error {
        PptxWriteError::Io { path, source } => IqlebError::write_error(Path::new(&path), source),
        PptxWriteError::TempUnusable { cause } => {
            IqlebError::temp_unusable("the staged PPTX package", cause)
        }
        PptxWriteError::Refused {
            code: "cancelled", ..
        } => cancel::cancelled(output, cancel::ENCODE),
        PptxWriteError::Refused {
            code: "io",
            message,
            ..
        } if crate::error::ends_with_out_of_descriptors(&message) => {
            IqlebError::write_ours(output, Ours::OutputOpenFileLimit { message })
        }
        PptxWriteError::Refused {
            code,
            stage,
            message,
        } => IqlebError::DocumentRefused {
            path: if code == "io" { output } else { input }
                .display()
                .to_string(),
            code,
            stage,
            message,
        },
    }
}
