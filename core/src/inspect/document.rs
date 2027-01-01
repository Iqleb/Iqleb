use super::Inspection;
use crate::convert::document_errors::{
    map_fb2_read_error, map_html_read_error, map_markdown_read_error, map_notebook_read_error,
    map_odt_read_error, map_rtf_read_error, map_rtfd_read_error, map_text_clipping_read_error,
};
use crate::format::{CsvOptions, Family, InputFormat};
use crate::note::{split_notes, Note, NoteDetail, NoteKind};
use crate::rich_content::{
    inspect_docx, inspect_pdf, read_epub, read_fb2, read_html_file, read_markdown_file,
    read_notebook, read_odt, read_plain_text_file, read_rtf_file, read_rtfd_bundle,
    read_text_clipping_file, summarize_document, summarize_with_roles, DocxReadError,
    EpubReadError, PdfReadError,
};
use crate::IqlebError;
use std::path::Path;

pub(super) fn inspect_document(
    input: &Path,
    format: InputFormat,
    csv: &CsvOptions,
) -> Result<Inspection, IqlebError> {
    let (document, pdf, scope) = match format {
        InputFormat::Docx => {
            let document = inspect_docx(input).map_err(|error| match error {
                DocxReadError::Io { path, source } => IqlebError::Io { path, source },
                DocxReadError::Refused {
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
            })?;
            (
                Some(document),
                None,
                "Read-only semantic DOCX inspection; rendered layout and full Word compatibility are not claimed.",
            )
        }
        InputFormat::Pdf => {
            let pdf = inspect_pdf(input).map_err(|error| match error {
                PdfReadError::Io { path, source } => IqlebError::Io { path, source },
                PdfReadError::Refused {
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
            })?;
            (
                None,
                Some(pdf),
                "Bounded semantic PDF inspection; conversion produces reflowed, editable Word content rather than a pixel-identical rendering.",
            )
        }
        InputFormat::Markdown => {
            let report =
                read_markdown_file(input).map_err(|e| map_markdown_read_error(input, e))?;
            (
                Some(summarize_with_roles(
                    &report.document,
                    &report.preview_roles,
                )),
                None,
                "Bounded semantic Markdown inspection; unsupported syntax is reported before DOCX conversion.",
            )
        }
        InputFormat::Html => {
            let report =
                read_html_file(input, &|| false).map_err(|e| map_html_read_error(input, e))?;
            (
                Some(summarize_document(&report.document)),
                None,
                "Bounded semantic HTML inspection; scripts, styles, frames and remote resources are reported and never run or fetched.",
            )
        }
        InputFormat::Rtf => {
            let report = read_rtf_file(input).map_err(|e| map_rtf_read_error(input, e))?;
            (
                Some(summarize_document(&report.document)),
                None,
                "Bounded semantic RTF inspection; dropped content is reported before conversion.",
            )
        }
        InputFormat::Rtfd => {
            let report = read_rtfd_bundle(input).map_err(|e| map_rtfd_read_error(input, e))?;
            (
                Some(summarize_document(&report.document)),
                None,
                "Bounded semantic RTFD bundle inspection (beta, macOS-first); dropped content and omitted attachments are reported before conversion.",
            )
        }
        InputFormat::TextClipping => {
            let report = read_text_clipping_file(input)
                .map_err(|e| map_text_clipping_read_error(input, e))?;
            (
                Some(summarize_document(&report.document)),
                None,
                "Bounded semantic macOS text clipping inspection (beta, macOS-first); property-list clippings work cross-platform while resource-fork clippings require macOS.",
            )
        }
        InputFormat::Epub => {
            let report = read_epub(input).map_err(|error| match error {
                EpubReadError::Io { path, source } => IqlebError::Io { path, source },
                EpubReadError::Refused {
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
            })?;
            (
                Some(summarize_document(&report.document)),
                None,
                "Read-only semantic EPUB inspection; reading order follows the package spine and fixed-layout or DRM-protected books are refused.",
            )
        }
        InputFormat::Fb2 => {
            let report = read_fb2(input).map_err(map_fb2_read_error)?;
            (
                Some(summarize_document(&report.document)),
                None,
                "Read-only semantic FictionBook inspection; note bodies follow the main body and external entities are refused.",
            )
        }
        InputFormat::Odt => {
            let report = read_odt(input).map_err(map_odt_read_error)?;
            (
                Some(summarize_document(&report.document)),
                None,
                "Read-only semantic ODT inspection, encrypted documents, macros and external entities are refused.",
            )
        }
        InputFormat::Ipynb => {
            let report = read_notebook(input).map_err(map_notebook_read_error)?;
            (
                Some(summarize_document(&report.document)),
                None,
                "Read-only semantic notebook inspection; nothing is run and HTML, SVG, JavaScript and widget outputs are dropped.",
            )
        }
        InputFormat::PlainText => {
            let document = read_plain_text_file(input, csv.input_encoding(input))?;
            (
                Some(summarize_document(&document)),
                None,
                "Read-only semantic plain-text document inspection.",
            )
        }
        InputFormat::Asciidoc | InputFormat::Rst => {
            let document = crate::convert::read_markup_document(
                input,
                format,
                &crate::ConversionCancellation::new(),
            )?;
            (
                Some(summarize_document(&document)),
                None,
                "Bounded semantic markup inspection; unsupported constructs are reported before conversion.",
            )
        }
        InputFormat::Eml | InputFormat::Mbox => {
            let document = crate::convert::read_mail_document(
                input,
                format,
                None,
                &crate::ConversionCancellation::new(),
            )?;
            (
                Some(summarize_document(&document)),
                None,
                "Bounded semantic mail inspection; attachments are listed and never extracted, encrypted messages are refused and nothing is fetched.",
            )
        }
        _ => unreachable!("only registered document inputs reach document inspection"),
    };
    let (notes, note_details) =
        split_notes([Note::new(scope, NoteDetail::new(NoteKind::DocumentScope))]);
    Ok(Inspection {
        notes,
        note_details,
        document,
        pdf,
        ..Inspection::empty(format, Family::Document)
    })
}
