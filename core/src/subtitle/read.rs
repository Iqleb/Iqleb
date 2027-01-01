use std::io::Read;
use std::path::Path;

use crate::format::InputEncoding;
use crate::read::{encoding, open_text, TextInput, TextSource};
use crate::{Detail, IqlebError};

pub const MAX_CAPTION_INPUT_BYTES: u64 = 32 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CaptionText {
    pub text: String,
    pub encoding: InputEncoding,
    pub byte_order_mark: bool,
}

fn byte_order_mark(path: &Path) -> Result<Option<InputEncoding>, IqlebError> {
    let mut head = [0u8; 3];
    let mut file = std::fs::File::open(path).map_err(|error| IqlebError::io(path, error))?;
    let read = file
        .read(&mut head)
        .map_err(|error| IqlebError::io(path, error))?;
    Ok(match &head[..read] {
        [0xEF, 0xBB, 0xBF] => Some(InputEncoding::Utf8),
        [0xFF, 0xFE, ..] => Some(InputEncoding::Utf16Le),
        [0xFE, 0xFF, ..] => Some(InputEncoding::Utf16Be),
        _ => None,
    })
}

pub fn read_captions(
    path: &Path,
    expected: &str,
    declared: Option<InputEncoding>,
) -> Result<CaptionText, IqlebError> {
    let TextInput { reader, trip } = open_text(path, TextSource::Delimited(declared))?;
    let mut bytes = Vec::new();
    reader
        .take(MAX_CAPTION_INPUT_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| trip.promote(encoding::text_io_error(path, true, error)))?;
    if bytes.len() as u64 > MAX_CAPTION_INPUT_BYTES {
        return Err(IqlebError::InvalidData {
            path: path.display().to_string(),
            expected: Detail::name(expected),
            detail: Detail::read_refused(format!(
                "the decoded text is larger than {} MiB, the most Iqleb converts",
                MAX_CAPTION_INPUT_BYTES / (1024 * 1024)
            )),
        });
    }
    let text = String::from_utf8(bytes).map_err(|_| {
        encoding::invalid_utf8(path, true).unwrap_or_else(|| {
            IqlebError::read_detail(path, Detail::read_refused("the text is not valid UTF-8"))
        })
    })?;
    let mark = byte_order_mark(path)?;
    Ok(CaptionText {
        text,
        encoding: declared.or(mark).unwrap_or(InputEncoding::Utf8),
        byte_order_mark: mark.is_some(),
    })
}
