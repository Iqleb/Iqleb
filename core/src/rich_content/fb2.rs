mod binary;
mod body;
mod encoding;
mod omission;
mod xml;

use std::io::Read;
use std::path::Path;

use thiserror::Error;

use crate::document_security::{
    read_single_entry, validate_book_xml, ProcessingLimits, SafetyCode, SafetyError, WorkControl,
    XmlLimits, MIB,
};

use self::body::Converter;
use super::{Document, DocumentSection};

pub(super) const PART: &str = "FictionBook";
pub(super) const MAX_INPUT_BYTES: u64 = 64 * MIB;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fb2ImportReport {
    pub document: Document,
    pub encoding: String,
}

#[derive(Debug, Error)]
pub enum Fb2ReadError {
    #[error("Could not read '{path}': {source}")]
    Io {
        path: String,
        #[source]
        source: std::io::Error,
    },
    #[error("'{path}' cannot be imported as FictionBook ({code} at {stage}): {message}")]
    Refused {
        path: String,
        code: &'static str,
        stage: &'static str,
        message: String,
    },
}

impl Fb2ReadError {
    pub const fn kind(&self) -> &'static str {
        match self {
            Self::Io { .. } => "io",
            Self::Refused { code, .. } => code,
        }
    }
}

fn refused(path: &str, error: SafetyError) -> Fb2ReadError {
    Fb2ReadError::Refused {
        path: path.to_owned(),
        code: error.code().as_str(),
        stage: error.stage(),
        message: match error.target_value() {
            Some(target) => format!("{target}: {}", error.detail()),
            None => error.detail().to_owned(),
        },
    }
}

pub fn read_fb2(input: &Path) -> Result<Fb2ImportReport, Fb2ReadError> {
    read_fb2_with_control(input, &WorkControl::default())
}

pub(crate) fn read_fb2_with_control(
    input: &Path,
    control: &WorkControl,
) -> Result<Fb2ImportReport, Fb2ReadError> {
    let path = input.display().to_string();
    let io_error = |source| Fb2ReadError::Io {
        path: path.clone(),
        source,
    };
    let limits = XmlLimits::default();
    let mut file = std::fs::File::open(input).map_err(io_error)?;
    let length = file.metadata().map_err(io_error)?.len();
    let bytes = if is_zip(input) {
        read_single_entry(
            &mut file,
            PART,
            ".fb2",
            &ProcessingLimits::default(),
            control,
        )
        .map_err(|error| refused(&path, error))?
    } else {
        if length > MAX_INPUT_BYTES {
            return Err(refused(
                &path,
                SafetyError::limit("fb2-input", "FictionBook bytes", length, MAX_INPUT_BYTES),
            ));
        }
        let mut bytes = Vec::new();
        file.take(MAX_INPUT_BYTES)
            .read_to_end(&mut bytes)
            .map_err(io_error)?;
        bytes
    };
    read_fb2_bytes(bytes, &limits, control).map_err(|error| refused(&path, error))
}

fn is_zip(input: &Path) -> bool {
    input
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("zip"))
}

fn read_fb2_bytes(
    bytes: Vec<u8>,
    limits: &XmlLimits,
    control: &WorkControl,
) -> Result<Fb2ImportReport, SafetyError> {
    let (text, encoding) = encoding::to_utf8(bytes)?;
    validate_book_xml(PART, &text, limits, control)?;
    let binaries = binary::collect(&text, control)?;
    let book = Converter::run(&text, binaries, control)?;
    if book.blocks.is_empty() {
        return Err(SafetyError::target(
            SafetyCode::UnsupportedContent,
            "fb2-content",
            PART,
            "the FictionBook has no readable text or images in its bodies",
        ));
    }
    let document = Document {
        metadata: book.metadata,
        media: book.media,
        sections: vec![DocumentSection {
            blocks: book.blocks,
            ..DocumentSection::default()
        }],
        diagnostics: book.counts.into_diagnostics(),
        ..Document::default()
    };
    document.validate().map_err(|error| {
        SafetyError::new(
            SafetyCode::Malformed,
            "fb2-model",
            format!("the converted FictionBook does not form a valid document: {error:?}"),
        )
    })?;
    Ok(Fb2ImportReport { document, encoding })
}

#[cfg(test)]
mod steps_tests;
#[cfg(test)]
mod tests;
