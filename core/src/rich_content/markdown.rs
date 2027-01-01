use std::borrow::Cow;
use std::collections::BTreeMap;
use std::fs::File;
use std::io::Read;
use std::ops::Range;
use std::path::Path;

use pulldown_cmark::{
    Alignment, BlockQuoteKind, Event, HeadingLevel as MarkdownHeadingLevel, LinkType,
    MetadataBlockKind, Options, Parser, Tag, TagEnd,
};
use thiserror::Error;

use html_text::HtmlText;

use self::budget::*;
use self::builders::*;
use self::diagnostics::*;
use self::emphasis::*;
use self::footnotes::*;
use self::importer::*;
use self::runs::*;
pub(crate) use self::source::wide_encoding;
use self::source::*;
pub(crate) use self::syntax::safe_link_target;
use self::syntax::*;

use self::tree_bound::*;
use self::writer::*;
use super::bidi::first_strong_direction;

use super::model::{is_same_document_fragment, strip_link_scheme, TIGHT_PARAGRAPH_STYLE};
use super::reasons::MarkdownReason;
use super::{
    drop_xml_invalid, normalize_carriage_returns, Diagnostic, DiagnosticAction, DiagnosticCode,
    DiagnosticLocation, DiagnosticSeverity, Document, DocumentBlock, DocumentSection,
    DroppedCharacter, DroppedPosition, FidelityImpact, HeaderFooterSet, HeadingLevel, Link,
    ListItem, Metadata, Paragraph, ParagraphAlignment, ParagraphStyle, PreviewBlockKind,
    PreviewRole, Run, SimpleTable, TableCell, TableRow, TextDirection, TextStyle,
};

pub const PAGE_BREAK_MARKER: &str = "<!-- iqleb:page-break -->";

const MAX_LINK_TARGET_BYTES: usize = 2_048;
pub const MAX_MARKDOWN_INPUT_BYTES: usize = 64 * 1024 * 1024;
const MAX_MODEL_TEXT_BYTES: usize = 8 * 1024 * 1024;
const MAX_EVENTS: usize = 200_000;
const MAX_TREE_NODE_BYTES: usize = 16 * MAX_EVENTS;
const BLOCK_TAG_WEIGHT: usize = 4;
const MAX_FOOTNOTE_DEFINITION_LINES: usize = 100_000;
const MAX_FOOTNOTE_LABEL_SCAN_BYTES: usize = 32 * 1024 * 1024 * 1024;
const MAX_FOOTNOTE_DEFINITION_RUN_SCAN_BYTES: usize = 64 * 1024 * 1024 * 1024;
const MAX_REJECTED_PAIR_BYTES: usize = 1024 * 1024;
const MAX_NESTING_DEPTH: usize = 32;
const LAST_LIST_LEVEL: usize = 8;
const MAX_DIAGNOSTICS: usize = 1_024;
const MAX_OUTPUT_BYTES: usize = 64 * 1024 * 1024;
const EMPTY_HTML_COMMENT: &str = "<!---->";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MarkdownImportReport {
    pub document: Document,
    pub preview_roles: Vec<PreviewRole>,
}

#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum MarkdownReadError {
    #[error("Markdown input is not valid UTF-8: invalid byte 0x{byte:02X} at offset {offset} (line {line}); re-save the file as UTF-8")]
    InvalidUtf8 {
        offset: usize,
        line: usize,
        byte: u8,
    },
    #[error("Markdown input looks like {encoding} text, not UTF-8 (invalid byte 0x{byte:02X} at offset {offset}, line {line}); re-save the file as UTF-8")]
    WideText {
        encoding: &'static str,
        offset: usize,
        line: usize,
        byte: u8,
    },
    #[error("Markdown input contains a NUL byte at offset {offset}")]
    InvalidCharacter { offset: usize },
    #[error("Markdown input is {actual} bytes; the limit is {limit} bytes")]
    InputTooLarge { actual: usize, limit: usize },
    #[error("Markdown parsing exceeded the {resource} limit of {limit}")]
    LimitExceeded {
        resource: &'static str,
        limit: usize,
    },
    #[error("Markdown import produced an invalid document model: {0:?}")]
    InvalidDocument(super::ModelValidationError),
}

#[derive(Debug, Error)]
pub enum MarkdownFileReadError {
    #[error("Could not read '{path}': {source}")]
    Io {
        path: String,
        #[source]
        source: std::io::Error,
    },
    #[error(transparent)]
    Markdown(#[from] MarkdownReadError),
}

impl MarkdownReadError {
    pub const fn kind(&self) -> &'static str {
        match self {
            Self::InvalidUtf8 { .. } | Self::WideText { .. } => "invalid-utf8",
            Self::InvalidCharacter { .. } => "invalid-input",
            Self::InputTooLarge { .. } | Self::LimitExceeded { .. } => "limit-exceeded",
            Self::InvalidDocument(_) => "invalid-document",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MarkdownWriteReport {
    pub markdown: String,
    pub diagnostics: Vec<Diagnostic>,
}

#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum MarkdownWriteError {
    #[error("Markdown serialization rejected the document model: {0:?}")]
    InvalidDocument(super::ModelValidationError),
    #[error("Markdown output exceeded the {limit}-byte limit")]
    OutputTooLarge { limit: usize },
    #[error("Markdown serialization exceeded the {resource} limit of {limit}")]
    LimitExceeded {
        resource: &'static str,
        limit: usize,
    },
}

impl MarkdownWriteError {
    pub const fn kind(&self) -> &'static str {
        match self {
            Self::InvalidDocument(_) => "invalid-document",
            Self::OutputTooLarge { .. } | Self::LimitExceeded { .. } => "limit-exceeded",
        }
    }
}

pub fn read_markdown(markdown: &str) -> Result<MarkdownImportReport, MarkdownReadError> {
    let markdown = markdown.strip_prefix('\u{feff}').unwrap_or(markdown);
    if markdown.len() > MAX_MARKDOWN_INPUT_BYTES {
        return Err(MarkdownReadError::InputTooLarge {
            actual: markdown.len(),
            limit: MAX_MARKDOWN_INPUT_BYTES,
        });
    }
    if let Some(offset) = markdown.as_bytes().iter().position(|byte| *byte == 0) {
        return Err(match wide_encoding(markdown.as_bytes()) {
            Some(encoding) => MarkdownReadError::WideText {
                encoding,
                offset,
                line: 1 + markdown.as_bytes()[..offset]
                    .iter()
                    .filter(|byte| **byte == b'\n')
                    .count(),
                byte: 0,
            },
            None => MarkdownReadError::InvalidCharacter { offset },
        });
    }
    let original = markdown;
    let (cleaned, dropped) = drop_xml_invalid(markdown);
    let cleaned = carriage_returns_to_line_feeds(cleaned);
    let mut importer = MarkdownImporter::default();
    let markdown = cleaned.as_ref();
    check_tree_node_bytes(markdown)?;
    let options = Options::ENABLE_TABLES
        | Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_TASKLISTS
        | Options::ENABLE_FOOTNOTES
        | Options::ENABLE_GFM
        | Options::ENABLE_MATH;

    let (markdown, offset) = match front_matter(markdown) {
        Some((kind, end)) => {
            importer.push(Event::Start(Tag::MetadataBlock(kind)), 0..end);
            (&markdown[end..], end)
        }
        None => (markdown, 0),
    };

    check_footnote_definition_lines(markdown)?;

    let mut events = 0usize;
    let mut depth = 0usize;
    let mut handle = |event: Event<'_>, range: Range<usize>| -> Result<(), MarkdownReadError> {
        if matches!(event, Event::End(TagEnd::Heading(_))) {
            if let Some(closing) = markdown.get(range.clone()).and_then(atx_heading_tail) {
                importer.trim_heading_tail(closing);
            }
        }
        let range = range.start + offset..range.end + offset;
        events += 1;
        if events > MAX_EVENTS {
            return Err(MarkdownReadError::LimitExceeded {
                resource: "parser event (start, text or end token) count",
                limit: MAX_EVENTS,
            });
        }
        if matches!(&event, Event::Start(_)) {
            depth += 1;
            if depth > MAX_NESTING_DEPTH {
                return Err(MarkdownReadError::LimitExceeded {
                    resource: "nesting depth",
                    limit: MAX_NESTING_DEPTH,
                });
            }
        }
        let is_end = matches!(&event, Event::End(_));
        importer.push(event, range);
        if importer.diagnostics.len() > MAX_DIAGNOSTICS {
            return Err(MarkdownReadError::LimitExceeded {
                resource: "diagnostic count",
                limit: MAX_DIAGNOSTICS,
            });
        }
        if is_end {
            depth = depth.saturating_sub(1);
        }
        Ok(())
    };
    let escaped = escape_rejected_pairs(markdown, options);
    let (parsed, escapes) = match &escaped {
        Some((text, escapes)) => (text.as_str(), escapes.as_slice()),
        None => (markdown, &[][..]),
    };
    for (event, range) in Parser::new_ext(parsed, options).into_offset_iter() {
        let inserted = escapes.partition_point(|&escape| escape < range.end)
            > escapes.partition_point(|&escape| escape < range.start);
        let parsed_len = range.len();
        let range = original_offset(escapes, range.start)..original_offset(escapes, range.end);
        let event = match event {
            _ if inserted => without_inserted_escapes(event, markdown, &range, parsed_len),
            Event::Code(_) if markdown[range.clone()].contains('\n') => {
                Event::Code(code_span_text(&markdown[range.clone()]).into())
            }
            event => event,
        };
        if matches!(event, Event::InlineMath(_)) && followed_by_digit(markdown, &range) {
            handle(Event::Text(markdown[range.clone()].into()), range)?;
        } else {
            handle(event, range)?;
        }
    }

    let references = std::mem::take(&mut importer.references);
    let mut found = BTreeMap::new();
    for character in dropped {
        let position = line_and_column(original, character.first_offset);
        found.insert(
            character.character,
            (character.count, character.first_offset, position),
        );
    }
    for (character, (count, offset)) in references {
        let position = line_and_column(cleaned.as_ref(), offset);
        found
            .entry(character)
            .and_modify(|(total, first, earliest)| {
                *total += count;
                if position < *earliest {
                    (*first, *earliest) = (offset, position);
                }
            })
            .or_insert((count, offset, position));
    }
    for (character, (count, offset, (line, column))) in found {
        let character = DroppedCharacter {
            character,
            count,
            first_offset: offset,
        };
        importer.diagnostics.push(Diagnostic {
            code: DiagnosticCode::UnsupportedContent,
            severity: DiagnosticSeverity::Warning,
            location: markdown_location(offset..offset + character.character.len_utf8()),
            construct: character.construct(),
            action: character.action(),
            fidelity_impact: character.fidelity_impact(),
            message: character.message(&DroppedPosition::Line { line, column }),
            reason: Some(character.reason(&DroppedPosition::Line { line, column })),
        });
    }
    let (document, preview_roles) = importer.finish();
    validate_import_budget(&document)?;
    document
        .validate()
        .map_err(MarkdownReadError::InvalidDocument)?;
    Ok(MarkdownImportReport {
        document,
        preview_roles,
    })
}

pub fn read_markdown_bytes(markdown: &[u8]) -> Result<MarkdownImportReport, MarkdownReadError> {
    if markdown.len() > MAX_MARKDOWN_INPUT_BYTES {
        return Err(MarkdownReadError::InputTooLarge {
            actual: markdown.len(),
            limit: MAX_MARKDOWN_INPUT_BYTES,
        });
    }
    let markdown = std::str::from_utf8(markdown).map_err(|error| invalid_utf8(markdown, error))?;
    read_markdown(markdown)
}

pub fn read_markdown_file(input: &Path) -> Result<MarkdownImportReport, MarkdownFileReadError> {
    let path = input.display().to_string();
    let io_error = |source| MarkdownFileReadError::Io {
        path: path.clone(),
        source,
    };
    let file = File::open(input).map_err(io_error)?;
    let length = file.metadata().map_err(io_error)?.len();
    if let Some(actual) = usize::try_from(length)
        .ok()
        .filter(|actual| *actual > MAX_MARKDOWN_INPUT_BYTES)
    {
        return Err(MarkdownReadError::InputTooLarge {
            actual,
            limit: MAX_MARKDOWN_INPUT_BYTES,
        }
        .into());
    }
    let mut bytes = Vec::new();
    file.take((MAX_MARKDOWN_INPUT_BYTES + 1) as u64)
        .read_to_end(&mut bytes)
        .map_err(io_error)?;
    read_markdown_bytes(&bytes).map_err(MarkdownFileReadError::Markdown)
}

pub fn write_markdown(document: &Document) -> Result<MarkdownWriteReport, MarkdownWriteError> {
    write_markdown_from(document, false)
}

pub(crate) fn write_plain_text_markdown(
    document: &Document,
) -> Result<MarkdownWriteReport, MarkdownWriteError> {
    write_markdown_from(document, true)
}

fn write_markdown_from(
    document: &Document,
    plain_text_source: bool,
) -> Result<MarkdownWriteReport, MarkdownWriteError> {
    document
        .validate()
        .map_err(MarkdownWriteError::InvalidDocument)?;
    validate_write_budget(document)?;
    MarkdownWriter::new(document, plain_text_source).finish()
}

mod budget;
mod builders;
mod diagnostics;
mod emphasis;
mod footnotes;
mod html_text;
mod importer;
mod runs;
mod source;
mod syntax;
mod tree_bound;
mod writer;

#[cfg(test)]
mod tests;
