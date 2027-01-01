use std::io::{Cursor, Read};

use crate::document_security::{SafetyCode, SafetyError, XmlDecoder};
use crate::format::CodePage;
use crate::read::code_page::decode_byte;

use super::{MAX_INPUT_BYTES, PART};

const UTF8_BOM: &[u8] = b"\xEF\xBB\xBF";

pub(super) fn to_utf8(bytes: Vec<u8>) -> Result<(Vec<u8>, String), SafetyError> {
    if matches!(bytes.get(..2), Some([0xFF, 0xFE] | [0xFE, 0xFF])) {
        let mut decoded = Vec::new();
        XmlDecoder::new(Cursor::new(bytes), PART)
            .take(MAX_INPUT_BYTES * 2)
            .read_to_end(&mut decoded)
            .map_err(|error| {
                error
                    .get_ref()
                    .and_then(|source| source.downcast_ref::<SafetyError>())
                    .cloned()
                    .unwrap_or_else(|| malformed(error.to_string()))
            })?;
        return Ok((decoded, "utf-16".to_owned()));
    }
    let bytes = match bytes.strip_prefix(UTF8_BOM) {
        Some(rest) => rest.to_vec(),
        None => bytes,
    };
    let label = declared_encoding(&bytes)
        .unwrap_or("utf-8")
        .to_ascii_lowercase();
    let decoded = match label.as_str() {
        "utf-8" | "utf8" => {
            std::str::from_utf8(&bytes).map_err(|error| {
                malformed(format!(
                    "the book is read as UTF-8, but byte {} is not valid UTF-8",
                    error.valid_up_to()
                ))
            })?;
            return Ok((bytes, label));
        }
        "iso-8859-1" | "latin1" | "us-ascii" | "ascii" => {
            bytes.iter().map(|&byte| char::from(byte)).collect()
        }
        _ => {
            let page = code_page(&label).ok_or_else(|| {
                SafetyError::target(
                    SafetyCode::UnsupportedFeature,
                    "fb2-encoding",
                    PART,
                    format!(
                        "the book declares the '{label}' encoding; FictionBook is read in UTF-8, UTF-16, ISO-8859-1 and the Windows and DOS code pages"
                    ),
                )
            })?;
            decode_code_page(&bytes, page, &label)?
        }
    };
    Ok((declare_utf8(decoded).into_bytes(), label))
}

fn code_page(label: &str) -> Option<CodePage> {
    let normalized = match label.strip_prefix("cp") {
        Some(number) if number.starts_with("12") || number == "874" => format!("windows-{number}"),
        _ => label.replace("ibm", "cp"),
    };
    CodePage::parse(&normalized)
}

fn decode_code_page(bytes: &[u8], page: CodePage, label: &str) -> Result<String, SafetyError> {
    bytes
        .iter()
        .enumerate()
        .map(|(offset, &byte)| {
            decode_byte(page, byte).ok_or_else(|| {
                malformed(format!(
                    "byte 0x{byte:02X} at offset {offset} has no character in {label}"
                ))
            })
        })
        .collect()
}

fn declaration_end(text: &[u8]) -> Option<usize> {
    let rest = text.strip_prefix(b"<?xml")?;
    rest.windows(2)
        .position(|pair| pair == b"?>")
        .map(|offset| offset + 5)
}

fn declared_encoding(text: &[u8]) -> Option<&str> {
    let declaration = std::str::from_utf8(&text[..declaration_end(text)?]).ok()?;
    let after = &declaration[declaration.find("encoding")? + "encoding".len()..];
    let after = after.trim_start().strip_prefix('=')?.trim_start();
    let quote = after.chars().next().filter(|c| matches!(c, '"' | '\''))?;
    let value = &after[1..];
    Some(value[..value.find(quote)?].trim())
}

fn declare_utf8(text: String) -> String {
    match declaration_end(text.as_bytes()) {
        Some(end) => format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>{}",
            &text[end + 2..]
        ),
        None => text,
    }
}

fn malformed(detail: impl Into<String>) -> SafetyError {
    SafetyError::target(SafetyCode::Malformed, "fb2-encoding", PART, detail)
}
