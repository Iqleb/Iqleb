use std::path::Path;

use crate::cancel::{cancelled, ConversionCancellation};
use crate::document_security::WorkControl;
use crate::format::{InputFormat, OutputFormat};
use crate::progress::Progress;
use crate::rich_content::{
    bundle_content_bytes, pdf_to_docx_on_existing, read_docx_for_text, read_epub, read_fb2,
    read_html_file, read_markdown_file, read_notebook, read_odt, read_pdf_for_plain_text,
    read_plain_text_file, read_rtf_file, read_rtfd_bundle, read_text_clipping_file,
    remove_photo_details, write_epub, write_html, write_markdown, write_odt, write_plain_text,
    write_plain_text_markdown, Document, DocxWriteError, PdfToDocxProgress, PdfToDocxStage,
};
use crate::IqlebError;

use super::document_errors::{
    map_docx_read_error, map_docx_write_error, map_epub_read_error, map_epub_write_error,
    map_fb2_read_error, map_html_read_error, map_html_write_error, map_markdown_read_error,
    map_markdown_write_error, map_notebook_read_error, map_odt_read_error, map_odt_write_error,
    map_pdf_to_docx_error, map_plain_text_write_error, map_rtf_read_error, map_rtfd_read_error,
    map_text_clipping_read_error,
};
use super::{
    check_output_compression, preflight_output_directory, process_resources, resolves_to_same_file,
    ConvertOptions, ConvertReport, DocumentConversionFidelity, DocumentConversionReport,
    OnExisting, TempOutput,
};

pub(super) fn refuse_document_loss(
    diagnostics: &[crate::rich_content::Diagnostic],
    output: &Path,
) -> Result<(), IqlebError> {
    let kinds = crate::rich_content::loss_kinds(diagnostics);
    if kinds.is_empty() {
        return Ok(());
    }
    Err(IqlebError::FidelityLoss {
        output: output.display().to_string(),
        kinds: kinds.join(", "),
        advice: String::new(),
    })
}

pub fn convert_pdf_to_docx_on_existing(
    input: &Path,
    output: &Path,
    on_existing: OnExisting,
    verify: bool,
    strip_metadata: bool,
    cancellation: &ConversionCancellation,
    mut progress: impl FnMut(PdfToDocxProgress),
) -> Result<ConvertReport, IqlebError> {
    // Admission stays uncancellable here so this route keeps reporting a
    // cancelled PDF as the `document-refused` shape its adapter defines.
    let _permit =
        process_resources().acquire(input, OutputFormat::Docx, &ConversionCancellation::new())?;
    run_pdf_to_docx(
        input,
        output,
        on_existing,
        false,
        verify,
        strip_metadata,
        cancellation,
        process_resources().progress(&mut progress as &mut dyn FnMut(PdfToDocxProgress)),
    )
}

#[allow(clippy::too_many_arguments)]
pub(super) fn run_pdf_to_docx(
    input: &Path,
    output: &Path,
    on_existing: OnExisting,
    fail_on_loss: bool,
    verify: bool,
    strip_metadata: bool,
    cancellation: &ConversionCancellation,
    progress: impl FnMut(PdfToDocxProgress),
) -> Result<ConvertReport, IqlebError> {
    check_output_compression(output, OutputFormat::Docx)?;
    if resolves_to_same_file(input, output) {
        return Err(IqlebError::OutputIsInput {
            path: input.display().to_string(),
        });
    }
    preflight_output_directory(output)?;

    let report = pdf_to_docx_on_existing(
        input,
        output,
        on_existing,
        fail_on_loss,
        verify,
        strip_metadata,
        cancellation,
        progress,
    )
    .map_err(|error| map_pdf_to_docx_error(input, output, error))?;
    let input_bytes = report.input_bytes;
    let output_bytes = report.output_bytes;

    Ok(ConvertReport {
        sheets: Vec::new(),
        verification: verify.then_some("structural"),
        image: None,
        rows: 0,
        input_bytes,
        output_bytes,
        notes: Vec::new(),
        note_details: Vec::new(),
        document: Some(report.into()),
    })
}

pub(super) fn read_markdown_document(input: &Path) -> Result<Document, IqlebError> {
    read_markdown_file(input)
        .map(|imported| imported.document)
        .map_err(|error| map_markdown_read_error(input, error))
}

pub(super) fn read_epub_document(input: &Path) -> Result<Document, IqlebError> {
    read_epub(input)
        .map(|imported| imported.document)
        .map_err(map_epub_read_error)
}

pub(super) fn read_fb2_document(input: &Path) -> Result<Document, IqlebError> {
    read_fb2(input)
        .map(|imported| imported.document)
        .map_err(map_fb2_read_error)
}

pub(super) fn read_notebook_document(input: &Path) -> Result<Document, IqlebError> {
    read_notebook(input)
        .map(|imported| imported.document)
        .map_err(map_notebook_read_error)
}

pub(super) fn read_odt_document(input: &Path) -> Result<Document, IqlebError> {
    read_odt(input)
        .map(|imported| imported.document)
        .map_err(map_odt_read_error)
}

pub(super) fn read_html_document(
    input: &Path,
    cancelled: &dyn Fn() -> bool,
) -> Result<Document, IqlebError> {
    read_html_file(input, cancelled)
        .map(|imported| imported.document)
        .map_err(|error| map_html_read_error(input, error))
}

pub(super) fn document_input_bytes(input: &Path) -> Result<u64, IqlebError> {
    if InputFormat::from_path(input).is_ok_and(InputFormat::is_bundle_directory) {
        bundle_content_bytes(input).map_err(|source| IqlebError::io(input, source))
    } else {
        std::fs::metadata(input)
            .map(|meta| meta.len())
            .map_err(|source| IqlebError::io(input, source))
    }
}

pub(super) fn read_rtf_document(input: &Path) -> Result<Document, IqlebError> {
    read_rtf_file(input)
        .map(|imported| imported.document)
        .map_err(|error| map_rtf_read_error(input, error))
}

pub(super) fn read_rtfd_document(input: &Path) -> Result<Document, IqlebError> {
    read_rtfd_bundle(input)
        .map(|imported| imported.document)
        .map_err(|error| map_rtfd_read_error(input, error))
}

pub(super) fn read_text_clipping_document(input: &Path) -> Result<Document, IqlebError> {
    read_text_clipping_file(input)
        .map(|imported| imported.document)
        .map_err(|error| map_text_clipping_read_error(input, error))
}

pub(super) fn read_docx_document(input: &Path) -> Result<Document, IqlebError> {
    read_docx_for_text(input)
        .map(|imported| imported.document)
        .map_err(map_docx_read_error)
}

pub(super) fn read_docx_document_with_media(input: &Path) -> Result<Document, IqlebError> {
    crate::rich_content::read_docx(input)
        .map(|imported| imported.document)
        .map_err(map_docx_read_error)
}

pub(super) fn read_document(
    input: &Path,
    format: InputFormat,
    options: &ConvertOptions,
    cancellation: &ConversionCancellation,
) -> Result<Document, IqlebError> {
    match format {
        InputFormat::Docx
            if matches!(options.to, OutputFormat::PlainText | OutputFormat::Markdown) =>
        {
            read_docx_document(input)
        }
        InputFormat::Docx => read_docx_document_with_media(input),
        InputFormat::Markdown => read_markdown_document(input),
        InputFormat::Html => read_html_document(input, &|| cancellation.is_cancelled()),
        InputFormat::Rtf => read_rtf_document(input),
        InputFormat::Rtfd => read_rtfd_document(input),
        InputFormat::TextClipping => read_text_clipping_document(input),
        InputFormat::Epub => read_epub_document(input),
        InputFormat::Fb2 => read_fb2_document(input),
        InputFormat::Odt => read_odt_document(input),
        InputFormat::Ipynb => read_notebook_document(input),
        InputFormat::PlainText => read_plain_text_file(input, options.csv.input_encoding(input)),
        _ => Err(IqlebError::UnsupportedConversion {
            from: format,
            to: options.to,
        }),
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn run_document_to_docx(
    input: &Path,
    output: &Path,
    on_existing: OnExisting,
    cancellation: &ConversionCancellation,
    fail_on_loss: bool,
    verify: bool,
    strip_metadata: bool,
    mut progress: impl FnMut(Progress),
    read: impl FnOnce(&Path) -> Result<Document, IqlebError>,
) -> Result<ConvertReport, IqlebError> {
    check_output_compression(output, OutputFormat::Docx)?;
    if resolves_to_same_file(input, output) {
        return Err(IqlebError::OutputIsInput {
            path: input.display().to_string(),
        });
    }
    let input_bytes = document_input_bytes(input)?;
    preflight_output_directory(output)?;
    let mut document = read(input)?;
    if strip_metadata {
        remove_photo_details(&mut document.media);
    }
    progress(Progress {
        rows: 0,
        bytes_read: Some(input_bytes),
        total_bytes: input_bytes,
        total_rows: None,
    });
    if fail_on_loss {
        refuse_document_loss(&document.diagnostics, output)?;
    }
    let control = WorkControl::with_default_deadline(cancellation.token().clone());
    let written = crate::rich_content::write_docx_on_existing(
        &document,
        output,
        &control,
        on_existing,
        verify,
    )
    .map_err(|error| match error {
        DocxWriteError::Refused {
            code: "cancelled", ..
        } => cancelled(output, "docx-write"),
        error => map_docx_write_error(input, output, error),
    })?;

    Ok(ConvertReport {
        sheets: Vec::new(),
        verification: verify.then_some("structural"),
        image: None,
        rows: 0,
        input_bytes,
        output_bytes: written.output_bytes,
        notes: Vec::new(),
        note_details: Vec::new(),
        document: Some(DocumentConversionReport {
            pages: None,
            fallback_pages: 0,
            fidelity: DocumentConversionFidelity::MarkdownSemanticEditable,
            diagnostics: written.diagnostics,
        }),
    })
}

pub(super) fn run_document_to_plain_text(
    input: &Path,
    output: &Path,
    on_existing: OnExisting,
    cancellation: &ConversionCancellation,
    mut progress: impl FnMut(Progress),
    read: impl FnOnce(&Path) -> Result<Document, IqlebError>,
) -> Result<ConvertReport, IqlebError> {
    check_output_compression(output, OutputFormat::PlainText)?;
    if resolves_to_same_file(input, output) {
        return Err(IqlebError::OutputIsInput {
            path: input.display().to_string(),
        });
    }
    let input_bytes = document_input_bytes(input)?;
    preflight_output_directory(output)?;
    let document = read(input)?;
    progress(Progress {
        rows: 0,
        bytes_read: Some(input_bytes),
        total_bytes: input_bytes,
        total_rows: None,
    });
    let written =
        write_plain_text(&document).map_err(|error| map_plain_text_write_error(output, error))?;
    let temp =
        TempOutput::reserve(output).map_err(|error| IqlebError::write_error(output, error))?;
    std::fs::write(temp.path(), &written.text)
        .map_err(|error| IqlebError::write_foreign(output, error))?;
    cancellation.checkpoint(output, "plain-text-write")?;
    temp.commit_with(output, on_existing)?;

    Ok(ConvertReport {
        sheets: Vec::new(),
        verification: None,
        image: None,
        rows: 0,
        input_bytes,
        output_bytes: written.text.len() as u64,
        notes: Vec::new(),
        note_details: Vec::new(),
        document: Some(DocumentConversionReport {
            pages: None,
            fallback_pages: 0,
            fidelity: DocumentConversionFidelity::PlainTextFlattened,
            diagnostics: written.diagnostics,
        }),
    })
}

pub(super) fn run_pdf_to_plain_text(
    input: &Path,
    output: &Path,
    on_existing: OnExisting,
    cancellation: &ConversionCancellation,
    mut progress: impl FnMut(PdfToDocxProgress),
) -> Result<ConvertReport, IqlebError> {
    check_output_compression(output, OutputFormat::PlainText)?;
    if resolves_to_same_file(input, output) {
        return Err(IqlebError::OutputIsInput {
            path: input.display().to_string(),
        });
    }
    preflight_output_directory(output)?;
    let imported = read_pdf_for_plain_text(input, cancellation, &mut progress)
        .map_err(|error| map_pdf_to_docx_error(input, output, error))?;
    let written = write_plain_text(&imported.document)
        .map_err(|error| map_plain_text_write_error(output, error))?;
    let temp =
        TempOutput::reserve(output).map_err(|error| IqlebError::write_error(output, error))?;
    std::fs::write(temp.path(), &written.text)
        .map_err(|error| IqlebError::write_foreign(output, error))?;
    cancellation.checkpoint(output, "plain-text-write")?;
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
        output_bytes: written.text.len() as u64,
        notes: Vec::new(),
        note_details: Vec::new(),
        document: Some(DocumentConversionReport {
            pages: Some(imported.pages),
            fallback_pages: imported.image_only_pages,
            fidelity: DocumentConversionFidelity::PlainTextFlattened,
            diagnostics: written.diagnostics,
        }),
    })
}

#[allow(clippy::too_many_arguments)]
pub(super) fn run_document_to_markdown(
    input: &Path,
    output: &Path,
    on_existing: OnExisting,
    cancellation: &ConversionCancellation,
    fail_on_loss: bool,
    verify: bool,
    mut progress: impl FnMut(Progress),
    plain_text_source: bool,
    read: impl FnOnce(&Path) -> Result<Document, IqlebError>,
) -> Result<ConvertReport, IqlebError> {
    check_output_compression(output, OutputFormat::Markdown)?;
    if resolves_to_same_file(input, output) {
        return Err(IqlebError::OutputIsInput {
            path: input.display().to_string(),
        });
    }
    let input_bytes = document_input_bytes(input)?;
    preflight_output_directory(output)?;
    let document = read(input)?;
    progress(Progress {
        rows: 0,
        bytes_read: Some(input_bytes),
        total_bytes: input_bytes,
        total_rows: None,
    });
    let written = if plain_text_source {
        write_plain_text_markdown(&document)
    } else {
        write_markdown(&document)
    }
    .map_err(|error| map_markdown_write_error(output, error))?;
    if fail_on_loss {
        refuse_document_loss(&written.diagnostics, output)?;
    }
    let temp =
        TempOutput::reserve(output).map_err(|error| IqlebError::write_error(output, error))?;
    std::fs::write(temp.path(), &written.markdown)
        .map_err(|error| IqlebError::write_foreign(output, error))?;
    if verify {
        verify_staged_markdown(
            &document,
            temp.path(),
            written.markdown.len() as u64,
            output,
        )?;
    }
    cancellation.checkpoint(output, "markdown-write")?;
    temp.commit_with(output, on_existing)?;

    Ok(ConvertReport {
        sheets: Vec::new(),
        verification: verify.then_some("structural"),
        image: None,
        rows: 0,
        input_bytes,
        output_bytes: written.markdown.len() as u64,
        notes: Vec::new(),
        note_details: Vec::new(),
        document: Some(DocumentConversionReport {
            pages: None,
            fallback_pages: 0,
            fidelity: DocumentConversionFidelity::MarkdownSemanticEditable,
            diagnostics: written.diagnostics,
        }),
    })
}

pub(super) fn verify_staged_markdown(
    document: &Document,
    staged: &Path,
    written_bytes: u64,
    output: &Path,
) -> Result<(), IqlebError> {
    crate::rich_content::verify_markdown_structure(document, staged, written_bytes).map_err(
        |error| IqlebError::DocumentRefused {
            path: output.display().to_string(),
            code: "verification-failed",
            stage: error.stage,
            message: error.message,
        },
    )
}

pub(super) fn document_title(input: &Path, options: &ConvertOptions) -> String {
    if options.input_stands_alone {
        return String::new();
    }
    input
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_default()
}

pub(super) fn run_document_to_html(
    input: &Path,
    output: &Path,
    on_existing: OnExisting,
    cancellation: &ConversionCancellation,
    options: &ConvertOptions,
    mut progress: impl FnMut(Progress),
    read: impl FnOnce(&Path) -> Result<Document, IqlebError>,
) -> Result<ConvertReport, IqlebError> {
    check_output_compression(output, OutputFormat::Html)?;
    if resolves_to_same_file(input, output) {
        return Err(IqlebError::OutputIsInput {
            path: input.display().to_string(),
        });
    }
    let input_bytes = std::fs::metadata(input)
        .map_err(|source| IqlebError::io(input, source))?
        .len();
    preflight_output_directory(output)?;
    let mut document = read(input)?;
    if options.image.strip_metadata() {
        remove_photo_details(&mut document.media);
    }
    progress(Progress {
        rows: 0,
        bytes_read: Some(input_bytes),
        total_bytes: input_bytes,
        total_rows: None,
    });
    let written = write_html(&document, &document_title(input, options))
        .map_err(|error| map_html_write_error(output, error))?;
    let temp =
        TempOutput::reserve(output).map_err(|error| IqlebError::write_error(output, error))?;
    std::fs::write(temp.path(), &written.html)
        .map_err(|error| IqlebError::write_foreign(output, error))?;
    cancellation.checkpoint(output, "html-write")?;
    temp.commit_with(output, on_existing)?;

    Ok(ConvertReport {
        sheets: Vec::new(),
        verification: None,
        image: None,
        rows: 0,
        input_bytes,
        output_bytes: written.html.len() as u64,
        notes: Vec::new(),
        note_details: Vec::new(),
        document: Some(DocumentConversionReport {
            pages: None,
            fallback_pages: 0,
            fidelity: DocumentConversionFidelity::HtmlSemanticReadable,
            diagnostics: written.diagnostics,
        }),
    })
}

pub(super) fn run_document_to_epub(
    input: &Path,
    output: &Path,
    on_existing: OnExisting,
    cancellation: &ConversionCancellation,
    options: &ConvertOptions,
    mut progress: impl FnMut(Progress),
    read: impl FnOnce(&Path) -> Result<Document, IqlebError>,
) -> Result<ConvertReport, IqlebError> {
    check_output_compression(output, OutputFormat::Epub)?;
    if resolves_to_same_file(input, output) {
        return Err(IqlebError::OutputIsInput {
            path: input.display().to_string(),
        });
    }
    let input_bytes = std::fs::metadata(input)
        .map_err(|source| IqlebError::io(input, source))?
        .len();
    preflight_output_directory(output)?;
    let mut document = read(input)?;
    if options.image.strip_metadata() {
        remove_photo_details(&mut document.media);
    }
    progress(Progress {
        rows: 0,
        bytes_read: Some(input_bytes),
        total_bytes: input_bytes,
        total_rows: None,
    });
    let written = write_epub(&document, &document_title(input, options), &|| {
        cancellation.is_cancelled()
    })
    .map_err(|error| map_epub_write_error(output, error))?;
    let temp =
        TempOutput::reserve(output).map_err(|error| IqlebError::write_error(output, error))?;
    std::fs::write(temp.path(), &written.bytes)
        .map_err(|error| IqlebError::write_foreign(output, error))?;
    cancellation.checkpoint(output, "epub-write")?;
    temp.commit_with(output, on_existing)?;

    Ok(ConvertReport {
        sheets: Vec::new(),
        verification: None,
        image: None,
        rows: 0,
        input_bytes,
        output_bytes: written.bytes.len() as u64,
        notes: Vec::new(),
        note_details: Vec::new(),
        document: Some(DocumentConversionReport {
            pages: None,
            fallback_pages: 0,
            fidelity: DocumentConversionFidelity::EpubSemanticReadable,
            diagnostics: written.diagnostics,
        }),
    })
}

pub(super) fn run_document_to_odt(
    input: &Path,
    output: &Path,
    on_existing: OnExisting,
    cancellation: &ConversionCancellation,
    strip_metadata: bool,
    mut progress: impl FnMut(Progress),
    read: impl FnOnce(&Path) -> Result<Document, IqlebError>,
) -> Result<ConvertReport, IqlebError> {
    check_output_compression(output, OutputFormat::Odt)?;
    if resolves_to_same_file(input, output) {
        return Err(IqlebError::OutputIsInput {
            path: input.display().to_string(),
        });
    }
    let input_bytes = std::fs::metadata(input)
        .map_err(|source| IqlebError::io(input, source))?
        .len();
    preflight_output_directory(output)?;
    let mut document = read(input)?;
    if strip_metadata {
        remove_photo_details(&mut document.media);
    }
    progress(Progress {
        rows: 0,
        bytes_read: Some(input_bytes),
        total_bytes: input_bytes,
        total_rows: None,
    });
    let written = write_odt(&document, &|| cancellation.is_cancelled())
        .map_err(|error| map_odt_write_error(output, error))?;
    let temp =
        TempOutput::reserve(output).map_err(|error| IqlebError::write_error(output, error))?;
    std::fs::write(temp.path(), &written.bytes)
        .map_err(|error| IqlebError::write_foreign(output, error))?;
    cancellation.checkpoint(output, "odt-write")?;
    temp.commit_with(output, on_existing)?;

    Ok(ConvertReport {
        sheets: Vec::new(),
        verification: None,
        image: None,
        rows: 0,
        input_bytes,
        output_bytes: written.bytes.len() as u64,
        notes: Vec::new(),
        note_details: Vec::new(),
        document: Some(DocumentConversionReport {
            pages: None,
            fallback_pages: 0,
            fidelity: DocumentConversionFidelity::ReflowedEditable,
            diagnostics: written.diagnostics,
        }),
    })
}
