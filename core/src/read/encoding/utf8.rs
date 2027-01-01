use std::io::Read;
use std::path::Path;

use super::super::{open_after_bom, TextInput};
use crate::{Detail, IqlebError, LegacyText, Ours, TextEncoding};

const SCAN_CHUNK: usize = 64 * 1024;

pub(crate) fn not_utf8(
    path: &Path,
    encoding: TextEncoding,
    delimited: bool,
    line: usize,
    byte: Option<u8>,
) -> IqlebError {
    let detail = if delimited && encoding == TextEncoding::Other {
        Ours::NotUtf8Delimited {
            line,
            byte,
            legacy: byte.map_or(LegacyText::Unknown, |_| legacy_text(path)),
        }
    } else {
        Ours::NotUtf8 {
            encoding,
            line,
            byte,
            declarable: delimited,
        }
    };
    IqlebError::InvalidData {
        path: path.display().to_string(),
        expected: Detail::name("UTF-8 text"),
        detail: Detail::ours(detail),
    }
}

fn legacy_text(path: &Path) -> LegacyText {
    let Ok(TextInput { reader, .. }) = open_after_bom(path) else {
        return LegacyText::Unknown;
    };
    let mut sample = Vec::new();
    if reader
        .take(SCAN_CHUNK as u64)
        .read_to_end(&mut sample)
        .is_err()
    {
        return LegacyText::Unknown;
    }
    if sample.len() == SCAN_CHUNK {
        sample.truncate(sample.iter().rposition(|&b| b < 0x80).map_or(0, |i| i + 1));
    }
    LegacyText::of(&sample)
}

fn newlines(bytes: &[u8]) -> usize {
    bytes.iter().filter(|&&b| b == b'\n').count()
}

fn first_invalid_utf8(path: &Path) -> Option<(usize, u8)> {
    let TextInput { mut reader, .. } = open_after_bom(path).ok()?;
    let mut chunk = vec![0u8; SCAN_CHUNK];
    let mut window: Vec<u8> = Vec::new();
    let mut lines_before = 0usize;
    loop {
        let n = reader.read(&mut chunk).ok()?;
        if n == 0 {
            return window.first().map(|&byte| (lines_before + 1, byte));
        }
        window.extend_from_slice(&chunk[..n]);
        match std::str::from_utf8(&window) {
            Ok(_) => {
                lines_before += newlines(&window);
                window.clear();
            }
            Err(e) => {
                let valid = e.valid_up_to();
                if e.error_len().is_some() {
                    return Some((lines_before + newlines(&window[..valid]) + 1, window[valid]));
                }
                lines_before += newlines(&window[..valid]);
                window.drain(..valid);
            }
        }
    }
}

pub(in crate::read) fn invalid_utf8_at(
    path: &Path,
    window: &[u8],
    first_line: usize,
    near: Option<usize>,
) -> Option<IqlebError> {
    let error = std::str::from_utf8(window).err()?;
    let at = error.valid_up_to();
    error.error_len()?;
    if near.is_some_and(|near| at.abs_diff(near) > 1) {
        return None;
    }
    let line = first_line + newlines(&window[..at]);
    Some(not_utf8(
        path,
        TextEncoding::Other,
        false,
        line,
        Some(window[at]),
    ))
}

pub(in crate::read) fn invalid_utf8_in(
    path: &Path,
    bytes: &[u8],
    first_line: usize,
) -> Option<IqlebError> {
    let at = std::str::from_utf8(bytes).err()?.valid_up_to();
    Some(not_utf8(
        path,
        TextEncoding::Other,
        false,
        first_line + newlines(&bytes[..at]),
        Some(bytes[at]),
    ))
}

pub(crate) fn invalid_utf8(path: &Path, delimited: bool) -> Option<IqlebError> {
    let (line, byte) = first_invalid_utf8(path)?;
    Some(not_utf8(
        path,
        TextEncoding::Other,
        delimited,
        line,
        Some(byte),
    ))
}
