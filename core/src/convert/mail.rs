use std::io::Write;
use std::path::Path;

use super::documents::{
    run_document_to_html, run_document_to_markdown, run_document_to_plain_text,
};
use super::stream::stream_document;
use super::{ConvertOptions, ConvertReport, OnExisting};
use crate::cancel::{self, ConversionCancellation};
use crate::format::{InputFormat, OutputFormat, Sheet, SheetKind, SheetSelector};
use crate::progress::Progress;
use crate::rich_content::{
    mailbox_message_count, read_mail_file, read_mailbox_message, remove_photo_details, Document,
    MailFileReadError, MailKind, MailReadError, MAX_MAIL_MESSAGES,
};
use crate::IqlebError;

fn kind_of(format: InputFormat) -> MailKind {
    match format {
        InputFormat::Mbox => MailKind::Mbox,
        _ => MailKind::Eml,
    }
}

const MIN_NAME_DIGITS: usize = 4;

fn name_width(total: usize) -> usize {
    total.to_string().len().max(MIN_NAME_DIGITS)
}

fn message_name(number: usize, total: usize) -> String {
    format!("{number:0width$}", width = name_width(total))
}

fn mail_error(input: &Path, error: MailFileReadError) -> IqlebError {
    match error {
        MailFileReadError::Io { path, source } => IqlebError::Io { path, source },
        MailFileReadError::Mail(MailReadError::Cancelled) => {
            cancel::cancelled(input, cancel::DECODE)
        }
        MailFileReadError::Mail(MailReadError::Refused {
            code,
            stage,
            message,
        }) => IqlebError::DocumentRefused {
            path: input.display().to_string(),
            code,
            stage,
            message,
        },
    }
}

fn mailbox_total(input: &Path) -> Result<usize, IqlebError> {
    mailbox_message_count(input, &|| false).map_err(|error| mail_error(input, error))
}

pub(crate) fn mailbox_message_sheets(input: &Path) -> Result<Vec<Sheet>, IqlebError> {
    let total = mailbox_total(input)?;
    Ok((1..=total.min(MAX_MAIL_MESSAGES))
        .map(|number| Sheet {
            name: message_name(number, total),
            kind: SheetKind::Worksheet,
            hidden: false,
        })
        .collect())
}

fn resolve_message(
    input: &Path,
    selector: &SheetSelector,
    total: usize,
) -> Result<usize, IqlebError> {
    let refuse = |message: String| IqlebError::DocumentRefused {
        path: input.display().to_string(),
        code: "selector-out-of-range",
        stage: "mail-select",
        message,
    };
    let by_name = |text: &str| {
        (1..=total)
            .find(|number| message_name(*number, total) == text)
            .map(|number| number - 1)
    };
    let found = match selector {
        SheetSelector::Name(text) => by_name(text),
        SheetSelector::Numeric { text, index } => by_name(text).or(Some(*index)),
        SheetSelector::Index(index) => Some(*index),
        SheetSelector::All => None,
    };
    found.filter(|index| *index < total).ok_or_else(|| {
        refuse(format!(
            "no message matches the selector: the mailbox has {total}, named {} to {} or numbered from 0 to {}",
            message_name(1, total),
            message_name(total, total),
            total.saturating_sub(1)
        ))
    })
}

pub(crate) fn check_mailbox_selector(
    input: &Path,
    selector: &SheetSelector,
) -> Result<(), IqlebError> {
    if *selector == SheetSelector::All {
        return Ok(());
    }
    resolve_message(input, selector, mailbox_total(input)?).map(|_| ())
}

pub(crate) fn read_mail_document(
    input: &Path,
    format: InputFormat,
    selector: Option<&SheetSelector>,
    cancellation: &ConversionCancellation,
) -> Result<Document, IqlebError> {
    let cancelled = || cancellation.is_cancelled();
    let imported = match selector.filter(|_| format == InputFormat::Mbox) {
        Some(selector) if *selector != SheetSelector::All => {
            let total = mailbox_total(input)?;
            let index = resolve_message(input, selector, total)?;
            read_mailbox_message(input, index, &cancelled)
        }
        _ => read_mail_file(input, kind_of(format), &cancelled),
    };
    imported
        .map(|imported| imported.document)
        .map_err(|error| mail_error(input, error))
}

pub(super) fn run_mail(
    input: &Path,
    output: &Path,
    on_existing: OnExisting,
    progress: &mut impl FnMut(Progress),
    format: InputFormat,
    options: &ConvertOptions,
    cancellation: &ConversionCancellation,
) -> Result<ConvertReport, IqlebError> {
    let to = options.to;
    let read = |path: &Path| read_mail_document(path, format, options.sheet.as_ref(), cancellation);
    match to {
        OutputFormat::Markdown => run_document_to_markdown(
            input,
            output,
            on_existing,
            cancellation,
            options.fail_on_loss,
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
        _ => Err(IqlebError::UnsupportedConversion { from: format, to }),
    }
}

pub(super) fn stream_mail(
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
    let mut document = read_mail_document(input, format, options.sheet.as_ref(), cancellation)?;
    if options.image.strip_metadata() {
        remove_photo_details(&mut document.media);
    }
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
