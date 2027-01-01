use std::path::Path;

use super::errors::refuse;
use crate::format::CodePage as P;
use crate::{InputEncoding, IqlebError};

pub(super) fn from_driver(byte: u8) -> Option<InputEncoding> {
    let page = match byte {
        0x01 | 0x09 | 0x0B | 0x0D | 0x0F | 0x11 | 0x15 | 0x18 | 0x19 | 0x1B => P::Cp437,
        0x02 | 0x0A | 0x0E | 0x10 | 0x12 | 0x14 | 0x16 | 0x1D | 0x25 | 0x37 => P::Cp850,
        0x03 | 0x57 | 0x58 | 0x59 => return Some(InputEncoding::Windows1252),
        0x08 | 0x17 | 0x66 => P::Cp865,
        0x1C | 0x6C => P::Cp863,
        0x1F | 0x22 | 0x23 | 0x40 | 0x64 | 0x87 => P::Cp852,
        0x24 => P::Cp860,
        0x26 | 0x65 => P::Cp866,
        0x50 | 0x7C => P::Windows874,
        0x67 => P::Cp861,
        0x6A | 0x86 => P::Cp737,
        0x6B | 0x88 => P::Cp857,
        0x7D => P::Windows1255,
        0x7E => P::Windows1256,
        0xC8 => P::Windows1250,
        0xC9 => P::Windows1251,
        0xCA => P::Windows1254,
        0xCB => P::Windows1253,
        0xCC => P::Windows1257,
        _ => return None,
    };
    Some(InputEncoding::CodePage(page))
}

pub(super) fn choose(
    path: &Path,
    driver: u8,
    declared: Option<InputEncoding>,
) -> Result<InputEncoding, IqlebError> {
    match declared {
        Some(InputEncoding::Utf16Le | InputEncoding::Utf16Be) => Err(refuse(
            path,
            "the input encoding is UTF-16, which a dBase table never uses",
        )),
        Some(encoding @ (InputEncoding::Gbk | InputEncoding::Big5)) => Err(refuse(
            path,
            format!("the input encoding is {encoding}, which Iqleb does not apply to a dBase table"),
        )),
        Some(encoding) => Ok(encoding),
        None => from_driver(driver).ok_or_else(|| {
            refuse(
                path,
                format!(
                    "its language driver byte is 0x{driver:02X}, which Iqleb does not map to a text encoding — name the encoding with --input-encoding"
                ),
            )
        }),
    }
}

pub(in crate::read) fn decode(encoding: InputEncoding, bytes: &[u8]) -> Result<String, u8> {
    match encoding {
        InputEncoding::Utf8 => match std::str::from_utf8(bytes) {
            Ok(text) => Ok(text.to_owned()),
            Err(error) => Err(bytes[error.valid_up_to()]),
        },
        InputEncoding::Windows1252 => bytes
            .iter()
            .map(|&byte| super::super::transcode::windows_1252(byte).ok_or(byte))
            .collect(),
        InputEncoding::CodePage(page) => bytes
            .iter()
            .map(|&byte| super::super::code_page::decode_byte(page, byte).ok_or(byte))
            .collect(),
        InputEncoding::Utf16Le
        | InputEncoding::Utf16Be
        | InputEncoding::Gbk
        | InputEncoding::Big5 => Err(bytes.first().copied().unwrap_or(0)),
    }
}
