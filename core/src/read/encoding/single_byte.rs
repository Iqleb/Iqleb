use std::fmt;

use super::unicode::has_constant_lane;
use crate::InputEncoding;

#[derive(Debug)]
pub(in crate::read) struct SingleByteText {
    pub(super) declared: InputEncoding,
    pub(super) byte: u8,
}

impl fmt::Display for SingleByteText {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "the file looks like single-byte text but the input encoding is set to {}",
            self.declared
        )
    }
}

impl std::error::Error for SingleByteText {}

#[derive(Debug)]
pub(in crate::read) struct EncodingConflict {
    pub declared: InputEncoding,
    pub found: InputEncoding,
}

impl fmt::Display for EncodingConflict {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "the file starts with a {} byte order mark but the input encoding is set to {}",
            self.found, self.declared
        )
    }
}

impl std::error::Error for EncodingConflict {}

pub(in crate::read) fn detect_single_byte_text(
    declared: InputEncoding,
    head: &[u8],
) -> Option<SingleByteText> {
    let printable = head
        .iter()
        .filter(|b| matches!(b, 0x20..=0x7E | b'\t' | b'\n' | b'\r'))
        .count();
    let controls = head.iter().filter(|b| matches!(b, 0x01..=0x1F)).count();
    (matches!(declared, InputEncoding::Utf16Le | InputEncoding::Utf16Be)
        && head.len() >= 2
        && head
            .iter()
            .any(|b| matches!(b, b'\n' | b',' | b';' | b'\t' | b'|'))
        && controls * 4 <= head.len()
        && !has_constant_lane(head)
        && printable * 10 >= head.len() * 9)
        .then(|| SingleByteText {
            declared,
            byte: head[0],
        })
}
