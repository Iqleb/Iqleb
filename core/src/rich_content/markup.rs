use std::fs::File;
use std::io::Read;
use std::path::Path;

use thiserror::Error;

use super::markdown::wide_encoding;
use super::{
    drop_xml_invalid, normalize_carriage_returns, Diagnostic, DiagnosticCode, DiagnosticLocation,
    DiagnosticSeverity, Document, DroppedPosition,
};

mod adoc;
mod adoc_inline;
mod build;
mod combining;
mod rst;
mod rst_inline;
mod rst_table;

pub const MAX_MARKUP_INPUT_BYTES: usize = 16 * 1024 * 1024;
const MAX_BLOCKS: usize = 200_000;
const MAX_TABLE_CELLS: usize = if cfg!(test) { 40_000 } else { 4_000_000 };
const MAX_TEXT_BYTES: usize = 8 * 1024 * 1024;
const MAX_DEPTH: usize = 16;
const MAX_LINE_VISITS: usize = 8_000_000;
const MAX_INLINE_DEPTH: usize = 6;
const MAX_INLINE_WORK: usize = 256 * 1024 * 1024;
const MAX_INLINE_SPAN: usize = 2048;
const TICK_INTERVAL: usize = 4096;

fn window(text: &str) -> &str {
    let mut end = text.len().min(MAX_INLINE_SPAN);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}

fn quoted_remainder<'a>(
    lines: &[&'a str],
    separator: char,
    quote: char,
) -> Option<(String, usize, &'a str)> {
    let mut value = String::new();
    for (index, line) in lines.iter().enumerate() {
        let mut rest = line.trim_start();
        if !rest.is_empty() {
            value.push(' ');
        }
        while let Some((before, after)) = rest.split_once(quote) {
            value.push_str(before);
            if let Some(escaped) = after.strip_prefix(quote) {
                value.push(quote);
                rest = escaped;
                continue;
            }
            let next = after.trim_start_matches(' ');
            let closes =
                next.is_empty() || next.starts_with(separator) || after.starts_with(separator);
            return closes.then_some((value, index + 1, after));
        }
        value.push_str(rest);
    }
    None
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MarkupSyntax {
    AsciiDoc,
    Rst,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MarkupImportReport {
    pub document: Document,
}

#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum MarkupReadError {
    #[error("input is not valid UTF-8: invalid byte 0x{byte:02X} at offset {offset} (line {line}); re-save the file as UTF-8")]
    InvalidUtf8 {
        offset: usize,
        line: usize,
        byte: u8,
    },
    #[error("input looks like {encoding} text, not UTF-8 (invalid byte 0x{byte:02X} at offset {offset}, line {line}); re-save the file as UTF-8")]
    WideText {
        encoding: &'static str,
        offset: usize,
        line: usize,
        byte: u8,
    },
    #[error("input contains a NUL byte at offset {offset}")]
    InvalidCharacter { offset: usize },
    #[error("input is {actual} bytes; the limit is {limit} bytes")]
    InputTooLarge { actual: usize, limit: usize },
    #[error("parsing exceeded the {resource} limit of {limit}")]
    LimitExceeded {
        resource: &'static str,
        limit: usize,
    },
    #[error("the conversion was cancelled")]
    Cancelled,
    #[error("import produced an invalid document model: {0:?}")]
    InvalidDocument(super::ModelValidationError),
}

impl MarkupReadError {
    pub const fn kind(&self) -> &'static str {
        match self {
            Self::InvalidUtf8 { .. } | Self::WideText { .. } => "invalid-utf8",
            Self::InvalidCharacter { .. } => "invalid-input",
            Self::InputTooLarge { .. } | Self::LimitExceeded { .. } => "limit-exceeded",
            Self::Cancelled => "cancelled",
            Self::InvalidDocument(_) => "invalid-document",
        }
    }
}

#[derive(Debug, Error)]
pub enum MarkupFileReadError {
    #[error("Could not read '{path}': {source}")]
    Io {
        path: String,
        #[source]
        source: std::io::Error,
    },
    #[error(transparent)]
    Markup(#[from] MarkupReadError),
}

pub fn read_markup(
    text: &str,
    syntax: MarkupSyntax,
) -> Result<MarkupImportReport, MarkupReadError> {
    read_markup_cancellable(text, syntax, &|| false)
}

pub fn read_markup_bytes(
    bytes: &[u8],
    syntax: MarkupSyntax,
) -> Result<MarkupImportReport, MarkupReadError> {
    read_bytes_cancellable(bytes, syntax, &|| false)
}

pub(crate) fn read_markup_file(
    input: &Path,
    syntax: MarkupSyntax,
    cancelled: &dyn Fn() -> bool,
) -> Result<MarkupImportReport, MarkupFileReadError> {
    let io_error = |source| MarkupFileReadError::Io {
        path: input.display().to_string(),
        source,
    };
    let file = File::open(input).map_err(io_error)?;
    let length = file.metadata().map_err(io_error)?.len();
    if let Some(actual) = usize::try_from(length)
        .ok()
        .filter(|actual| *actual > MAX_MARKUP_INPUT_BYTES)
    {
        return Err(MarkupReadError::InputTooLarge {
            actual,
            limit: MAX_MARKUP_INPUT_BYTES,
        }
        .into());
    }
    let mut bytes = Vec::new();
    file.take((MAX_MARKUP_INPUT_BYTES + 1) as u64)
        .read_to_end(&mut bytes)
        .map_err(io_error)?;
    Ok(read_bytes_cancellable(&bytes, syntax, cancelled)?)
}

fn read_bytes_cancellable(
    bytes: &[u8],
    syntax: MarkupSyntax,
    cancelled: &dyn Fn() -> bool,
) -> Result<MarkupImportReport, MarkupReadError> {
    if bytes.len() > MAX_MARKUP_INPUT_BYTES {
        return Err(MarkupReadError::InputTooLarge {
            actual: bytes.len(),
            limit: MAX_MARKUP_INPUT_BYTES,
        });
    }
    let text = std::str::from_utf8(bytes).map_err(|error| {
        let offset = error.valid_up_to();
        let line = 1 + bytes[..offset]
            .iter()
            .filter(|byte| **byte == b'\n')
            .count();
        let byte = bytes[offset];
        match wide_encoding(bytes) {
            Some(encoding) => MarkupReadError::WideText {
                encoding,
                offset,
                line,
                byte,
            },
            None => MarkupReadError::InvalidUtf8 { offset, line, byte },
        }
    })?;
    read_markup_cancellable(text, syntax, cancelled)
}

fn read_markup_cancellable(
    text: &str,
    syntax: MarkupSyntax,
    cancelled: &dyn Fn() -> bool,
) -> Result<MarkupImportReport, MarkupReadError> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    if text.len() > MAX_MARKUP_INPUT_BYTES {
        return Err(MarkupReadError::InputTooLarge {
            actual: text.len(),
            limit: MAX_MARKUP_INPUT_BYTES,
        });
    }
    if let Some(offset) = text.as_bytes().iter().position(|byte| *byte == 0) {
        return Err(match wide_encoding(text.as_bytes()) {
            Some(encoding) => MarkupReadError::WideText {
                encoding,
                offset,
                line: 1 + text.as_bytes()[..offset]
                    .iter()
                    .filter(|byte| **byte == b'\n')
                    .count(),
                byte: 0,
            },
            None => MarkupReadError::InvalidCharacter { offset },
        });
    }
    let (text, _) = normalize_carriage_returns(text);
    let (text, dropped) = drop_xml_invalid(&text);
    let dropped = dropped
        .iter()
        .map(|character| Diagnostic {
            code: DiagnosticCode::UnsupportedContent,
            severity: DiagnosticSeverity::Warning,
            location: DiagnosticLocation::default(),
            construct: character.construct(),
            action: character.action(),
            fidelity_impact: character.fidelity_impact(),
            message: character.message(&DroppedPosition::Unlocated),
            reason: Some(character.reason(&DroppedPosition::Unlocated)),
        })
        .collect();
    let document = match syntax {
        MarkupSyntax::AsciiDoc => adoc::parse(&text, dropped, cancelled)?,
        MarkupSyntax::Rst => rst::parse(&text, dropped, cancelled)?,
    };
    document
        .validate()
        .map_err(MarkupReadError::InvalidDocument)?;
    Ok(MarkupImportReport { document })
}

#[cfg(test)]
mod table_size_tests;
#[cfg(test)]
mod tests;
