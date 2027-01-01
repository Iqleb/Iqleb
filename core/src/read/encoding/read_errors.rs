use std::path::Path;
use std::str::Utf8Error;

use super::binary::BinaryFormat;
use super::compression::UnannouncedCompression;
use super::single_byte::{EncodingConflict, SingleByteText};
use super::unicode::{ByteOrderMark, UndeclaredUtf16};
use super::utf8::{invalid_utf8, not_utf8};
use crate::{Detail, IqlebError, Ours, TextEncoding};

pub(crate) fn text_io_error(path: &Path, delimited: bool, e: std::io::Error) -> IqlebError {
    let source = e.get_ref();
    if let Some(format) = source.and_then(|s| s.downcast_ref::<BinaryFormat>()) {
        let extension = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or_default();
        return IqlebError::InvalidData {
            path: path.display().to_string(),
            expected: Detail::name(format!("a .{extension} text file")),
            detail: Detail::read_refused(format),
        };
    }
    if let Some(found) = source.and_then(|s| s.downcast_ref::<UnannouncedCompression>()) {
        return IqlebError::InvalidData {
            path: path.display().to_string(),
            expected: Detail::name(format!("a .{} text file", found.extension)),
            detail: Detail::read_refused(found),
        };
    }
    if let Some(mark) = source.and_then(|s| s.downcast_ref::<ByteOrderMark>()) {
        return not_utf8(path, mark.encoding, delimited, 1, Some(mark.byte));
    }
    if let Some(found) = source.and_then(|s| s.downcast_ref::<UndeclaredUtf16>()) {
        let byte = matches!(
            found.encoding,
            TextEncoding::Utf16Le | TextEncoding::Utf16Be
        )
        .then_some(0x00);
        return not_utf8(path, found.encoding, delimited, 1, byte);
    }
    if let Some(found) = source.and_then(|s| s.downcast_ref::<SingleByteText>()) {
        return IqlebError::InvalidData {
            path: path.display().to_string(),
            expected: Detail::name(format!("{} text", found.declared)),
            detail: Detail::ours(Ours::InvalidEncodedText {
                encoding: found.declared,
                line: 1,
                offset: 0,
                byte: Some(found.byte),
            }),
        };
    }
    if let Some(conflict) = source.and_then(|s| s.downcast_ref::<EncodingConflict>()) {
        return IqlebError::InvalidData {
            path: path.display().to_string(),
            expected: Detail::name(format!("{} text", conflict.declared)),
            detail: Detail::ours(Ours::EncodingConflict {
                declared: conflict.declared,
                found: conflict.found,
            }),
        };
    }
    if source.is_some_and(|s| s.is::<Utf8Error>()) {
        if let Some(error) = invalid_utf8(path, delimited) {
            return error;
        }
    }
    IqlebError::io(path, e)
}

pub(crate) fn csv_read_error(path: &Path, detail: impl ToString) -> IqlebError {
    let message = detail.to_string();
    if message.contains("Encountered UTF-8 error") || message.contains("Encountered invalid UTF-8")
    {
        if let Some(error) = invalid_utf8(path, true) {
            return error;
        }
        if let Some(line) = line_in(&message) {
            return not_utf8(path, TextEncoding::Other, true, line, None);
        }
    }
    if let Some(ours) = ragged_row(&message) {
        return IqlebError::ReadFailed {
            path: path.display().to_string(),
            detail: Detail::ours(ours),
        };
    }
    IqlebError::read(path, message)
}

fn ragged_row(message: &str) -> Option<Ours> {
    let rest = message
        .split_once("incorrect number of fields for line ")?
        .1;
    let mut numbers = rest
        .split(|c: char| !c.is_ascii_digit())
        .filter(|n| !n.is_empty())
        .map(str::parse::<usize>);
    Some(Ours::CsvRowFieldCount {
        line: numbers.next()?.ok()?,
        expected: numbers.next()?.ok()?,
        found: numbers.next()?.ok()?,
    })
}

fn line_in(message: &str) -> Option<usize> {
    let tail = &message[message.rfind("line ")? + 5..];
    let digits = tail.len() - tail.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    tail[..digits].parse().ok()
}

pub(crate) fn serde_json_error(path: &Path, e: &serde_json::Error) -> Option<IqlebError> {
    if e.to_string().contains("invalid unicode code point") {
        invalid_utf8(path, false)
    } else {
        None
    }
}
