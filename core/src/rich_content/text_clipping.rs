use std::fs::File;
use std::io::Read;
use std::path::Path;

use thiserror::Error;

use super::html::{read_html_bytes, HtmlReadError};
use super::plain_text_read::document_from_text;
use super::plist_extract::{is_xml_plist_prefix, parse_bplist, parse_xml_plist, PlistValue};
use super::resource_fork::{parse_resource_fork, MAX_RSRC_BYTES};
use super::rtf::{read_with_attachments, RtfReadError, MAX_RTF_INPUT_BYTES, MEMORY_STAGE};
use super::{
    Diagnostic, DiagnosticAction, DiagnosticCode, DiagnosticLocation, DiagnosticSeverity, Document,
    FidelityImpact, ModelValidationError,
};
use crate::read::guard::Budget;
use crate::IqlebError;

pub const MAX_TEXT_CLIPPING_BYTES: usize = MAX_RTF_INPUT_BYTES;
const MAX_TEXT_CLIPPING_DOCUMENT_BYTES: u64 = 64 * 1024 * 1024;

const MAC_ROMAN_HIGH: [char; 128] = [
    'Ä', 'Å', 'Ç', 'É', 'Ñ', 'Ö', 'Ü', 'á', 'à', 'â', 'ä', 'ã', 'å', 'ç', 'é', 'è', 'ê', 'ë', 'í',
    'ì', 'î', 'ï', 'ñ', 'ó', 'ò', 'ô', 'ö', 'õ', 'ú', 'ù', 'û', 'ü', '†', '°', '¢', '£', '§', '•',
    '¶', 'ß', '®', '©', '™', '´', '¨', '≠', 'Æ', 'Ø', '∞', '±', '≤', '≥', '¥', 'µ', '∂', '∑', '∏',
    'π', '∫', 'ª', 'º', 'Ω', 'æ', 'ø', '¿', '¡', '¬', '√', 'ƒ', '≈', '∆', '«', '»', '…',
    '\u{00a0}', 'À', 'Ã', 'Õ', 'Œ', 'œ', '–', '—', '“', '”', '‘', '’', '÷', '◊', 'ÿ', 'Ÿ', '⁄',
    '€', '‹', '›', 'ﬁ', 'ﬂ', '‡', '·', '‚', '„', '‰', 'Â', 'Ê', 'Á', 'Ë', 'È', 'Í', 'Î', 'Ï', 'Ì',
    'Ó', 'Ô', '\u{f8ff}', 'Ò', 'Ú', 'Û', 'Ù', 'ı', 'ˆ', '˜', '¯', '˘', '˙', '˚', '¸', '˝', '˛',
    'ˇ',
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextClippingImportReport {
    pub document: Document,
}

#[derive(Debug, Error)]
pub enum TextClippingReadError {
    #[error("This .textClipping file is not a recognized binary or XML property list")]
    NotTextClipping,
    #[error("This .textClipping stores its content in a macOS resource fork, which is not available on this operating system; re-save or copy the clipping on macOS")]
    ResourceForkUnavailable,
    #[error("This .textClipping contains no supported RTF, HTML, or plain-text flavor")]
    NoSupportedTextFlavor,
    #[error("Malformed .textClipping data: {0}")]
    Malformed(&'static str),
    #[error(".textClipping input exceeded the {resource} limit of {limit}")]
    LimitExceeded {
        resource: &'static str,
        limit: usize,
    },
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
    #[error(transparent)]
    Html(#[from] HtmlReadError),
    #[error("Text clipping import produced an invalid document model: {0:?}")]
    InvalidDocument(ModelValidationError),
}

impl TextClippingReadError {
    pub const fn kind(&self) -> &'static str {
        match self {
            Self::NotTextClipping | Self::Malformed(_) => "malformed",
            Self::ResourceForkUnavailable | Self::NoSupportedTextFlavor => "unsupported-feature",
            Self::LimitExceeded { .. } => "limit-exceeded",
            Self::Io { .. } => "io",
            Self::Memory(_) => "needs-memory",
            Self::Rtf(error) => error.kind(),
            Self::Html(error) => error.kind(),
            Self::InvalidDocument(_) => "invalid-document",
        }
    }
}

fn mac_roman_to_string(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|&byte| {
            if byte < 0x80 {
                char::from(byte)
            } else {
                MAC_ROMAN_HIGH[usize::from(byte - 0x80)]
            }
        })
        .collect()
}

fn utf16_to_string(bytes: &[u8]) -> String {
    let (little_endian, payload) = if let Some(rest) = bytes.strip_prefix(&[0xff, 0xfe]) {
        (true, rest)
    } else if let Some(rest) = bytes.strip_prefix(&[0xfe, 0xff]) {
        (false, rest)
    } else {
        let mut odd_zero = 0usize;
        let mut even_zero = 0usize;
        let mut odd_small = 0usize;
        let mut even_small = 0usize;
        for pair in bytes.as_chunks::<2>().0 {
            if pair[1] == 0 {
                odd_zero += 1;
            }
            if pair[0] == 0 {
                even_zero += 1;
            }
            if pair[1] < 0x10 {
                odd_small += 1;
            }
            if pair[0] < 0x10 {
                even_small += 1;
            }
        }
        let little = if odd_zero != even_zero {
            odd_zero > even_zero
        } else {
            odd_small >= even_small
        };
        (little, bytes)
    };
    let units = payload.as_chunks::<2>().0.iter().map(|pair| {
        if little_endian {
            u16::from_le_bytes(*pair)
        } else {
            u16::from_be_bytes(*pair)
        }
    });
    char::decode_utf16(units)
        .map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER))
        .collect()
}

fn plain_document(text: &str) -> Result<Document, TextClippingReadError> {
    document_from_text(text, |bytes| {
        if bytes > MAX_TEXT_CLIPPING_DOCUMENT_BYTES {
            Err(TextClippingReadError::LimitExceeded {
                resource: "text clipping paragraphs",
                limit: MAX_TEXT_CLIPPING_DOCUMENT_BYTES as usize,
            })
        } else {
            Ok(())
        }
    })
}

fn finalize_document(
    mut document: Document,
    ignored_count: usize,
) -> Result<TextClippingImportReport, TextClippingReadError> {
    if ignored_count > 0 {
        document.diagnostics.push(Diagnostic {
            code: DiagnosticCode::UnsupportedContent,
            severity: DiagnosticSeverity::Warning,
            location: DiagnosticLocation::default(),
            construct: "clipping flavor".to_owned(),
            action: DiagnosticAction::Omitted,
            fidelity_impact: FidelityImpact::PartialContent,
            message: format!(
                "Non-text or unsupported clipping flavors were omitted: {ignored_count}."
            ),
            reason: None,
        });
    }
    document
        .validate()
        .map_err(TextClippingReadError::InvalidDocument)?;
    Ok(TextClippingImportReport { document })
}

fn read_rtf_flavor(bytes: &[u8], budget: &Budget) -> Result<Document, TextClippingReadError> {
    read_with_attachments(bytes, None, budget)
        .map(|report| report.document)
        .map_err(|error| match error {
            RtfReadError::NeedsMemory { needed } => {
                TextClippingReadError::Memory(Box::new(budget.refusal(MEMORY_STAGE, needed)))
            }
            error => error.into(),
        })
}

pub fn read_text_clipping_bytes(
    bytes: &[u8],
) -> Result<TextClippingImportReport, TextClippingReadError> {
    read_bytes_within(bytes, &Budget::for_conversion(Path::new("")))
}

fn read_bytes_within(
    bytes: &[u8],
    budget: &Budget,
) -> Result<TextClippingImportReport, TextClippingReadError> {
    if bytes.is_empty() {
        return Err(TextClippingReadError::ResourceForkUnavailable);
    }
    if bytes.len() > MAX_TEXT_CLIPPING_BYTES {
        return Err(TextClippingReadError::LimitExceeded {
            resource: "clipping bytes",
            limit: MAX_TEXT_CLIPPING_BYTES,
        });
    }
    let flavors = if bytes.starts_with(b"bplist00") {
        parse_bplist(bytes)?
    } else if is_xml_plist_prefix(bytes) {
        parse_xml_plist(bytes)?
    } else {
        return Err(TextClippingReadError::NotTextClipping);
    };

    let document = if let Some(rtf) = flavors.entries.get("public.rtf") {
        read_rtf_flavor(rtf.as_bytes(), budget)?
    } else if let Some(html) = flavors.entries.get("public.html") {
        read_html_bytes(html.as_bytes(), &|| false)?.document
    } else if let Some(utf8) = flavors.entries.get("public.utf8-plain-text") {
        plain_document(&String::from_utf8_lossy(utf8.as_bytes()))?
    } else if let Some(utf16) = flavors
        .entries
        .get("public.utf16-plain-text")
        .or_else(|| flavors.entries.get("public.utf16-external-plain-text"))
    {
        match utf16 {
            PlistValue::Text(text) => plain_document(text)?,
            PlistValue::Data(bytes) => plain_document(&utf16_to_string(bytes))?,
        }
    } else if let Some(plain) = flavors.entries.get("public.plain-text") {
        match std::str::from_utf8(plain.as_bytes()) {
            Ok(text) => plain_document(text)?,
            Err(_) => plain_document(&mac_roman_to_string(plain.as_bytes()))?,
        }
    } else if let Some(mac) = flavors.entries.get("com.apple.traditional-mac-plain-text") {
        match mac {
            PlistValue::Text(text) => plain_document(text)?,
            PlistValue::Data(bytes) => plain_document(&mac_roman_to_string(bytes))?,
        }
    } else {
        return Err(TextClippingReadError::NoSupportedTextFlavor);
    };

    finalize_document(document, flavors.ignored_count)
}

pub fn read_text_clipping_resource_fork(
    bytes: &[u8],
) -> Result<TextClippingImportReport, TextClippingReadError> {
    read_resource_fork_within(bytes, &Budget::for_conversion(Path::new("")))
}

fn read_resource_fork_within(
    bytes: &[u8],
    budget: &Budget,
) -> Result<TextClippingImportReport, TextClippingReadError> {
    if bytes.is_empty() {
        return Err(TextClippingReadError::NoSupportedTextFlavor);
    }
    if bytes.len() > MAX_RSRC_BYTES {
        return Err(TextClippingReadError::LimitExceeded {
            resource: "resource fork bytes",
            limit: MAX_RSRC_BYTES,
        });
    }
    let fork = parse_resource_fork(bytes)?;
    let document = if let Some(rtf) = fork.entries.get(b"RTF ") {
        read_rtf_flavor(rtf, budget)?
    } else if let Some(html) = fork.entries.get(b"HTML") {
        read_html_bytes(html, &|| false)?.document
    } else if let Some(utf8) = fork.entries.get(b"utf8") {
        plain_document(&String::from_utf8_lossy(utf8))?
    } else if let Some(utxt) = fork.entries.get(b"utxt") {
        plain_document(&utf16_to_string(utxt))?
    } else if let Some(mac) = fork.entries.get(b"TEXT") {
        plain_document(&mac_roman_to_string(mac))?
    } else {
        return Err(TextClippingReadError::NoSupportedTextFlavor);
    };

    finalize_document(document, fork.ignored_count)
}

pub fn read_text_clipping_file(
    path: &Path,
) -> Result<TextClippingImportReport, TextClippingReadError> {
    read_file_within(path, &Budget::for_conversion(path))
}

fn read_file_within(
    path: &Path,
    budget: &Budget,
) -> Result<TextClippingImportReport, TextClippingReadError> {
    let io_error = |target: &Path, source| TextClippingReadError::Io {
        path: target.display().to_string(),
        source,
    };
    let mut bytes = Vec::new();
    File::open(path)
        .map_err(|source| io_error(path, source))?
        .take(MAX_TEXT_CLIPPING_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|source| io_error(path, source))?;
    if bytes.len() > MAX_TEXT_CLIPPING_BYTES {
        return Err(TextClippingReadError::LimitExceeded {
            resource: "clipping bytes",
            limit: MAX_TEXT_CLIPPING_BYTES,
        });
    }
    if bytes.is_empty() {
        return read_empty_data_fork(path, budget);
    }
    read_bytes_within(&bytes, budget)
}

#[cfg(target_os = "macos")]
fn read_empty_data_fork(
    path: &Path,
    budget: &Budget,
) -> Result<TextClippingImportReport, TextClippingReadError> {
    let rsrc = path.join("..namedfork").join("rsrc");
    let mut bytes = Vec::new();
    let Ok(file) = File::open(&rsrc) else {
        return Err(TextClippingReadError::ResourceForkUnavailable);
    };
    file.take(MAX_RSRC_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|source| TextClippingReadError::Io {
            path: rsrc.display().to_string(),
            source,
        })?;
    if bytes.is_empty() {
        return Err(TextClippingReadError::NoSupportedTextFlavor);
    }
    read_resource_fork_within(&bytes, budget)
}

#[cfg(not(target_os = "macos"))]
fn read_empty_data_fork(
    _path: &Path,
    _budget: &Budget,
) -> Result<TextClippingImportReport, TextClippingReadError> {
    Err(TextClippingReadError::ResourceForkUnavailable)
}

#[cfg(test)]
mod tests;
