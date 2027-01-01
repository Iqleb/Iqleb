use std::path::Path;

use crate::cancel::ConversionCancellation;
use crate::format::{InputFormat, OutputFormat};
use crate::rich_content::{
    read_pdf_for_markdown, write_markdown, PdfToDocxProgress, PdfToDocxStage,
};
use crate::IqlebError;

use super::document_errors::{map_markdown_write_error, map_pdf_to_docx_error};
use super::{
    check_output_compression, check_output_is_not_input, preflight_output_directory, ConvertReport,
    DocumentConversionFidelity, DocumentConversionReport, OnExisting, TempOutput,
};

pub(super) fn run_pdf_to_markdown(
    input: &Path,
    output: &Path,
    on_existing: OnExisting,
    fail_on_loss: bool,
    verify: bool,
    cancellation: &ConversionCancellation,
    mut progress: impl FnMut(PdfToDocxProgress),
) -> Result<ConvertReport, IqlebError> {
    check_output_compression(output, OutputFormat::Markdown)?;
    check_output_is_not_input(input, output, InputFormat::Pdf)?;
    preflight_output_directory(output)?;
    let imported = read_pdf_for_markdown(input, cancellation, &mut progress)
        .map_err(|error| map_pdf_to_docx_error(input, output, error))?;
    progress(PdfToDocxProgress {
        stage: PdfToDocxStage::Writing,
        completed_pages: imported.pages,
        total_pages: Some(imported.pages),
    });
    let written = write_markdown(&imported.document)
        .map_err(|error| map_markdown_write_error(output, error))?;
    if fail_on_loss {
        super::documents::refuse_document_loss(&written.diagnostics, output)?;
    }
    let temp =
        TempOutput::reserve(output).map_err(|error| IqlebError::write_error(output, error))?;
    std::fs::write(temp.path(), &written.markdown)
        .map_err(|error| IqlebError::write_foreign(output, error))?;
    if verify {
        super::documents::verify_staged_markdown(
            &imported.document,
            temp.path(),
            written.markdown.len() as u64,
            output,
        )?;
    }
    cancellation.checkpoint(output, "markdown-write")?;
    temp.commit_with(output, on_existing)?;
    progress(PdfToDocxProgress {
        stage: PdfToDocxStage::Complete,
        completed_pages: imported.pages,
        total_pages: Some(imported.pages),
    });

    Ok(ConvertReport {
        sheets: Vec::new(),
        verification: verify.then_some("structural"),
        image: None,
        rows: 0,
        input_bytes: imported.input_bytes,
        output_bytes: written.markdown.len() as u64,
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
