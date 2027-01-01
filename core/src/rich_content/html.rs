mod build;
mod dom;
mod encoding;
mod findings;
mod grid;
mod image;
mod limits;
mod lists;
mod math;
mod pages;
mod tables;

pub(super) use self::lists::{collapse_spaces, marker_format, ordered_marker, LIST_FORMATS};

use std::fs::File;
use std::io::Read;
use std::path::Path;
use std::rc::Rc;

use thiserror::Error;

pub(super) use math::runs_together;

use self::build::BuildError;
use self::dom::{Budget, Dom};
use self::encoding::{Decoded, EncodingError, EncodingSource};

pub(super) use self::encoding::decode_labelled;
pub(crate) use self::grid::{read_tables, HtmlTable, HtmlTables};
use self::limits::FEED_CHUNK_BYTES;
use self::pages::Pages;
use super::{Document, ModelValidationError, MAX_MARKDOWN_INPUT_BYTES};

pub const MAX_HTML_INPUT_BYTES: usize = MAX_MARKDOWN_INPUT_BYTES;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HtmlImportReport {
    pub document: Document,
    pub encoding: &'static str,
}

#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum HtmlReadError {
    #[error("HTML input is {actual} bytes; the limit is {limit} bytes")]
    InputTooLarge { actual: usize, limit: usize },
    #[error("HTML input declares the {label} encoding, which Iqleb does not read; re-save the page as UTF-8")]
    UnsupportedEncoding { label: String },
    #[error("HTML parsing exceeded the {resource} limit of {limit}")]
    LimitExceeded {
        resource: &'static str,
        limit: usize,
    },
    #[error("HTML reading was cancelled")]
    Cancelled,
    #[error("HTML import produced an invalid document model: {0:?}")]
    InvalidDocument(ModelValidationError),
}

impl HtmlReadError {
    pub const fn kind(&self) -> &'static str {
        match self {
            Self::InputTooLarge { .. } | Self::LimitExceeded { .. } => "limit-exceeded",
            Self::UnsupportedEncoding { .. } => "unsupported-encoding",
            Self::Cancelled => "cancelled",
            Self::InvalidDocument(_) => "invalid-document",
        }
    }
}

#[derive(Debug, Error)]
pub enum HtmlFileReadError {
    #[error("Could not read '{path}': {source}")]
    Io {
        path: String,
        #[source]
        source: std::io::Error,
    },
    #[error(transparent)]
    Html(#[from] HtmlReadError),
}

pub fn read_html_file(
    input: &Path,
    cancelled: &dyn Fn() -> bool,
) -> Result<HtmlImportReport, HtmlFileReadError> {
    let path = input.display().to_string();
    let io = |source| HtmlFileReadError::Io {
        path: path.clone(),
        source,
    };
    let file = File::open(input).map_err(io)?;
    let length = file.metadata().map_err(io)?.len();
    if let Some(actual) = usize::try_from(length)
        .ok()
        .filter(|actual| *actual > MAX_HTML_INPUT_BYTES)
    {
        return Err(HtmlReadError::InputTooLarge {
            actual,
            limit: MAX_HTML_INPUT_BYTES,
        }
        .into());
    }
    let mut bytes = Vec::new();
    file.take((MAX_HTML_INPUT_BYTES + 1) as u64)
        .read_to_end(&mut bytes)
        .map_err(io)?;
    Ok(read_html_bytes(&bytes, cancelled)?)
}

pub fn read_html_bytes(
    bytes: &[u8],
    cancelled: &dyn Fn() -> bool,
) -> Result<HtmlImportReport, HtmlReadError> {
    if bytes.len() > MAX_HTML_INPUT_BYTES {
        return Err(HtmlReadError::InputTooLarge {
            actual: bytes.len(),
            limit: MAX_HTML_INPUT_BYTES,
        });
    }
    let Decoded {
        text,
        charset,
        source,
        replaced,
    } = encoding::decode(bytes).map_err(|EncodingError::Unsupported(label)| {
        HtmlReadError::UnsupportedEncoding { label }
    })?;
    let dom = parse(&text, cancelled)?;
    drop(text);
    let mut document = build::build(&dom).map_err(|BuildError::Limit { resource, limit }| {
        HtmlReadError::LimitExceeded { resource, limit }
    })?;
    document.diagnostics.extend(encoding_diagnostics(
        charset.label(),
        source,
        replaced,
        bytes,
    ));
    document
        .validate()
        .map_err(HtmlReadError::InvalidDocument)?;
    Ok(HtmlImportReport {
        document,
        encoding: charset.label(),
    })
}

fn encoding_diagnostics(
    label: &'static str,
    source: EncodingSource,
    replaced: usize,
    bytes: &[u8],
) -> Vec<super::Diagnostic> {
    let mut findings = findings::Findings::default();
    if source == EncodingSource::Assumed && !bytes.is_ascii() {
        findings.encoding_assumed = Some(label);
    }
    if replaced > 0 {
        findings.replaced = Some((label, replaced));
    }
    findings.into_diagnostics()
}

pub(super) fn linear_math(source: &str) -> Option<Option<String>> {
    let dom = parse(source, &|| false).ok()?;
    let mut findings = findings::Findings::default();
    let mut text = String::new();
    grid::push_text(&dom, dom::DOCUMENT, &mut text, &mut 0, &mut findings);
    let words: Vec<_> = text.split_ascii_whitespace().collect();
    Some((findings.equations > 0).then(|| words.join(" ")))
}

fn parse(text: &str, cancelled: &dyn Fn() -> bool) -> Result<Dom, HtmlReadError> {
    let budget = Rc::new(Budget::default());
    let mut pages = Pages::new(&budget);
    let mut rest = text.strip_prefix('\u{feff}').unwrap_or(text);
    while !rest.is_empty() {
        if cancelled() {
            return Err(HtmlReadError::Cancelled);
        }
        let mut end = rest.len().min(FEED_CHUNK_BYTES);
        while !rest.is_char_boundary(end) {
            end += 1;
        }
        pages.read(&rest[..end]);
        refuse_exceeded(&budget)?;
        rest = &rest[end..];
    }
    let dom = pages.finish();
    refuse_exceeded(&budget)?;
    Ok(dom)
}

fn refuse_exceeded(budget: &Budget) -> Result<(), HtmlReadError> {
    match budget.exceeded() {
        Some((resource, limit)) => Err(HtmlReadError::LimitExceeded { resource, limit }),
        None => Ok(()),
    }
}

#[cfg(test)]
mod work_tests;
