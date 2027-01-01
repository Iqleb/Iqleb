use std::io::Write;
use std::path::Path;

use super::documents::{
    run_document_to_docx, run_document_to_html, run_document_to_markdown,
    run_document_to_plain_text,
};
use super::stream::stream_document;
use super::{ConvertOptions, ConvertReport, OnExisting};
use crate::cancel::{self, ConversionCancellation};
use crate::format::{InputFormat, OutputFormat};
use crate::progress::Progress;
use crate::rich_content::{
    read_markup_file, Document, MarkupFileReadError, MarkupReadError, MarkupSyntax,
};
use crate::IqlebError;

fn syntax_of(format: InputFormat) -> (MarkupSyntax, &'static str) {
    match format {
        InputFormat::Rst => (MarkupSyntax::Rst, "rst-read"),
        _ => (MarkupSyntax::AsciiDoc, "asciidoc-read"),
    }
}

pub(crate) fn read_markup_document(
    input: &Path,
    format: InputFormat,
    cancellation: &ConversionCancellation,
) -> Result<Document, IqlebError> {
    let (syntax, stage) = syntax_of(format);
    read_markup_file(input, syntax, &|| cancellation.is_cancelled())
        .map(|imported| imported.document)
        .map_err(|error| match error {
            MarkupFileReadError::Io { path, source } => IqlebError::Io { path, source },
            MarkupFileReadError::Markup(MarkupReadError::Cancelled) => {
                cancel::cancelled(input, cancel::DECODE)
            }
            MarkupFileReadError::Markup(error) => IqlebError::DocumentRefused {
                path: input.display().to_string(),
                code: error.kind(),
                stage,
                message: error.to_string(),
            },
        })
}

pub(super) fn run_markup(
    input: &Path,
    output: &Path,
    on_existing: OnExisting,
    progress: &mut impl FnMut(Progress),
    format: InputFormat,
    options: &ConvertOptions,
    cancellation: &ConversionCancellation,
) -> Result<ConvertReport, IqlebError> {
    let fail_on_loss = options.fail_on_loss;
    let read = |path: &Path| read_markup_document(path, format, cancellation);
    match options.to {
        OutputFormat::Docx => run_document_to_docx(
            input,
            output,
            on_existing,
            cancellation,
            fail_on_loss,
            options.verify_structure,
            options.image.strip_metadata(),
            progress,
            read,
        ),
        OutputFormat::Markdown => run_document_to_markdown(
            input,
            output,
            on_existing,
            cancellation,
            fail_on_loss,
            false,
            progress,
            false,
            read,
        ),
        OutputFormat::PlainText => {
            run_document_to_plain_text(input, output, on_existing, cancellation, progress, read)
        }
        OutputFormat::Html => run_document_to_html(
            input,
            output,
            on_existing,
            cancellation,
            options,
            progress,
            read,
        ),
        _ => Err(IqlebError::UnsupportedConversion {
            from: format,
            to: options.to,
        }),
    }
}

pub(super) fn stream_markup(
    input: &Path,
    writer: &mut impl Write,
    format: InputFormat,
    options: &ConvertOptions,
    cancellation: &ConversionCancellation,
    progress: impl FnMut(Progress),
) -> Result<ConvertReport, IqlebError> {
    let input_bytes = std::fs::metadata(input)
        .map_err(|error| IqlebError::io(input, error))?
        .len();
    let document = read_markup_document(input, format, cancellation)?;
    stream_document(
        input,
        &document,
        input_bytes,
        writer,
        format,
        options,
        cancellation,
        progress,
    )
}
