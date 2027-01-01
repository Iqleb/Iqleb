use std::collections::BTreeMap;
use std::fs::File;
use std::io::Read;
use std::path::Path;

use thiserror::Error;

use self::reader::Parser;
use super::{
    Document, DocumentSection, ModelValidationError, MAX_MARKDOWN_INPUT_BYTES as MAX_INPUT_BYTES,
};
use crate::read::guard::Budget;
use crate::IqlebError;

mod builder;
mod charset;
mod diagnostics;
mod fields;
mod lexer;
#[cfg(test)]
mod memory_tests;
mod reader;

pub const MAX_RTF_INPUT_BYTES: usize = MAX_INPUT_BYTES;
const MAX_GROUP_DEPTH: usize = 100;
const MAX_CONTROL_WORD_BYTES: usize = 32;
const MAX_PARAMETER_DIGITS: usize = 10;
const MAX_TEXT_BYTES: usize = 8 * 1024 * 1024;
const MAX_RUNS: usize = 500_000;
const MAX_BLOCKS: usize = 200_000;
const MAX_CELLS: usize = 200_000;
const MAX_OBJECTS: usize = 100_000;
const MAX_IMAGES: usize = 1_024;
const MAX_IMAGE_BYTES: usize = 16 * 1024 * 1024;
const MAX_TOTAL_IMAGE_BYTES: usize = 64 * 1024 * 1024;
const MAX_INFO_BYTES: usize = 4_096;
const MAX_LIST_LEVEL: u8 = 8;
pub(super) const MEMORY_STAGE: &str = "RTF document";

pub(super) use self::charset::Charset;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RtfImportReport {
    pub document: Document,
}

#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum RtfReadError {
    #[error("RTF input does not start with an RTF header")]
    NotRtf,
    #[error("RTF input ends before its groups or binary data are complete")]
    Truncated,
    #[error("RTF text uses code page {page}, which Iqleb cannot read")]
    UnreadableCodePage { page: u16 },
    #[error("RTF input is {actual} bytes; the limit is {limit} bytes")]
    InputTooLarge { actual: usize, limit: usize },
    #[error("RTF parsing exceeded the {resource} limit of {limit}")]
    LimitExceeded {
        resource: &'static str,
        limit: usize,
    },
    #[error("the RTF document needs {needed} bytes of memory, more than is safe to use")]
    NeedsMemory { needed: u64 },
    #[error("RTF import produced an invalid document model: {0:?}")]
    InvalidDocument(ModelValidationError),
}

impl RtfReadError {
    pub const fn kind(&self) -> &'static str {
        match self {
            Self::NotRtf | Self::Truncated => "malformed",
            Self::UnreadableCodePage { .. } => "unsupported-feature",
            Self::InputTooLarge { .. } | Self::LimitExceeded { .. } => "limit-exceeded",
            Self::NeedsMemory { .. } => "needs-memory",
            Self::InvalidDocument(_) => "invalid-document",
        }
    }
}

#[derive(Debug, Error)]
pub enum RtfFileReadError {
    #[error("Could not read '{path}': {source}")]
    Io {
        path: String,
        #[source]
        source: std::io::Error,
    },
    #[error(transparent)]
    Memory(Box<IqlebError>),
    #[error(transparent)]
    Rtf(#[from] RtfReadError),
}

pub(super) type AttachmentResolver<'a> = dyn FnMut(&str, bool) -> Option<Vec<u8>> + 'a;

pub fn read_rtf_bytes(bytes: &[u8]) -> Result<RtfImportReport, RtfReadError> {
    read_bytes_within(bytes, &Budget::for_conversion(Path::new("")))
}

fn read_bytes_within(bytes: &[u8], budget: &Budget) -> Result<RtfImportReport, RtfReadError> {
    read_with_attachments(bytes, None, budget)
}

pub(super) fn read_with_attachments(
    bytes: &[u8],
    resolver: Option<&mut AttachmentResolver<'_>>,
    budget: &Budget,
) -> Result<RtfImportReport, RtfReadError> {
    if bytes.len() > MAX_RTF_INPUT_BYTES {
        return Err(RtfReadError::InputTooLarge {
            actual: bytes.len(),
            limit: MAX_RTF_INPUT_BYTES,
        });
    }
    let parsed = Parser::new(bytes, resolver, budget).parse()?;
    let document = Document {
        metadata: parsed.metadata,
        media: parsed.media,
        sections: vec![DocumentSection {
            blocks: parsed.blocks,
            ..DocumentSection::default()
        }],
        diagnostics: parsed.dropped.diagnostics(),
        header_footers: BTreeMap::new(),
        pages: Vec::new(),
    };
    document.validate().map_err(RtfReadError::InvalidDocument)?;
    Ok(RtfImportReport { document })
}

pub fn read_rtf_file(path: &Path) -> Result<RtfImportReport, RtfFileReadError> {
    read_file_within(path, &Budget::for_conversion(path))
}

fn read_file_within(path: &Path, budget: &Budget) -> Result<RtfImportReport, RtfFileReadError> {
    let io_error = |source| RtfFileReadError::Io {
        path: path.display().to_string(),
        source,
    };
    let mut bytes = Vec::new();
    File::open(path)
        .map_err(io_error)?
        .take(MAX_RTF_INPUT_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(io_error)?;
    read_bytes_within(&bytes, budget).map_err(|error| match error {
        RtfReadError::NeedsMemory { needed } => {
            RtfFileReadError::Memory(Box::new(budget.refusal(MEMORY_STAGE, needed)))
        }
        error => error.into(),
    })
}
