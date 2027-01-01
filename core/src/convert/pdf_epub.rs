use std::path::Path;

use crate::cancel::ConversionCancellation;
use crate::format::OutputFormat;
use crate::rich_content::{
    read_pdf_for_epub, remove_photo_details, write_epub, PdfToDocxProgress, PdfToDocxStage,
};
use crate::IqlebError;

use super::document_errors::{map_epub_write_error, map_pdf_to_docx_error};
use super::documents::document_title;
use super::{
    check_output_compression, preflight_output_directory, resolves_to_same_file, ConvertOptions,
    ConvertReport, DocumentConversionFidelity, DocumentConversionReport, OnExisting, TempOutput,
};

pub(super) fn run_pdf_to_epub(
    input: &Path,
    output: &Path,
    on_existing: OnExisting,
    options: &ConvertOptions,
    cancellation: &ConversionCancellation,
    mut progress: impl FnMut(PdfToDocxProgress),
) -> Result<ConvertReport, IqlebError> {
    check_output_compression(output, OutputFormat::Epub)?;
    if resolves_to_same_file(input, output) {
        return Err(IqlebError::OutputIsInput {
            path: input.display().to_string(),
        });
    }
    preflight_output_directory(output)?;
    let mut imported = read_pdf_for_epub(input, cancellation, &mut progress)
        .map_err(|error| map_pdf_to_docx_error(input, output, error))?;
    if options.image.strip_metadata() {
        remove_photo_details(&mut imported.document.media);
    }
    progress(PdfToDocxProgress {
        stage: PdfToDocxStage::Writing,
        completed_pages: imported.pages,
        total_pages: Some(imported.pages),
    });
    let written = write_epub(&imported.document, &document_title(input, options), &|| {
        cancellation.is_cancelled()
    })
    .map_err(|error| map_epub_write_error(output, error))?;
    let temp =
        TempOutput::reserve(output).map_err(|error| IqlebError::write_error(output, error))?;
    std::fs::write(temp.path(), &written.bytes)
        .map_err(|error| IqlebError::write_foreign(output, error))?;
    cancellation.checkpoint(output, "epub-write")?;
    temp.commit_with(output, on_existing)?;
    progress(PdfToDocxProgress {
        stage: PdfToDocxStage::Complete,
        completed_pages: imported.pages,
        total_pages: Some(imported.pages),
    });

    Ok(ConvertReport {
        sheets: Vec::new(),
        verification: None,
        image: None,
        rows: 0,
        input_bytes: imported.input_bytes,
        output_bytes: written.bytes.len() as u64,
        notes: Vec::new(),
        note_details: Vec::new(),
        document: Some(DocumentConversionReport {
            pages: Some(imported.pages),
            fallback_pages: imported.image_only_pages,
            fidelity: DocumentConversionFidelity::ReflowedEditable,
            diagnostics: written.diagnostics,
        }),
    })
}
