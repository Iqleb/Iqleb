use super::{is_early, is_formula, u16_at, Stream, BIFF5, BIFF8, BOF};

const DIMENSIONS: u16 = 0x0200;
const UNREFUSED_VERSIONS: [u16; 3] = [0x0000, 0x0003, 0x0004];
const BIFF8_DIMENSIONS: usize = 14;
const BIFF5_DIMENSIONS: usize = 10;
const TOKENS_AT: usize = 22;
const COUNT_AT: usize = 20;
const KIND_HIGH_BYTE_BACK: u64 = 3;

fn walk(stream: &mut Stream<'_>, edits: &mut Vec<(u64, u8)>) -> Option<Result<(), String>> {
    let mut header = [0; 4];
    let mut first = true;
    let mut extents = true;
    while stream.position + 4 <= stream.size {
        let start = stream.position;
        stream.read(&mut header)?;
        let kind = u16_at(&header, 0)?;
        let length = usize::from(u16_at(&header, 2)?);
        let data = stream.position;
        if first {
            if kind & 0xFF != BOF || length < 2 {
                return None;
            }
            stream.read(&mut header[..2])?;
            let version = u16_at(&header, 0)?;
            extents = matches!(version, BIFF5 | BIFF8);
            if !extents && !is_early(kind, version) {
                if UNREFUSED_VERSIONS.contains(&version) {
                    return Some(Ok(()));
                }
                return Some(Err(format!(
                    "invalid-data: the first BOF record of the workbook stream declares version {version:#06x}, which is neither Excel 5.0/95 (0x0500) nor Excel 97-2003 (0x0600) nor an earlier Excel version; re-save the workbook in a spreadsheet application"
                )));
            }
            first = false;
        } else if extents && kind == DIMENSIONS && length > BIFF8_DIMENSIONS {
            edits.push((stream.file_offset(data - KIND_HIGH_BYTE_BACK)?, 0));
        } else if extents
            && kind == DIMENSIONS
            && length != BIFF5_DIMENSIONS
            && length != BIFF8_DIMENSIONS
        {
            return Some(Err(format!(
                "invalid-data: the DIMENSIONS record at offset {start} of the workbook stream is {length} bytes long, shorter than the 14 bytes of an Excel 97-2003 sheet extent; re-save the workbook in a spreadsheet application"
            )));
        } else if is_formula(kind) && kind != 0x0006 && length >= TOKENS_AT {
            let mut body = vec![0; length.min(u16::MAX as usize)];
            stream.read(&mut body)?;
            let holds_tokens = u16_at(&body, COUNT_AT)
                .is_some_and(|declared| TOKENS_AT + usize::from(declared) <= length);
            if extents && !holds_tokens {
                return Some(Err(format!(
                    "invalid-data: the FORMULA record with id {kind:#06x} at offset {start} of the workbook stream does not hold a complete formula cell, so its cell cannot be read; re-save the workbook in a spreadsheet application"
                )));
            }
            edits.push((stream.file_offset(data - KIND_HIGH_BYTE_BACK)?, 0));
        }
        stream.position = data + length as u64;
    }
    Some(Ok(()))
}

pub(super) fn edits(stream: &mut Stream<'_>) -> Result<Vec<(u64, u8)>, String> {
    let mut edits = Vec::new();
    match walk(stream, &mut edits) {
        Some(Err(message)) => Err(message),
        Some(Ok(())) => Ok(edits),
        None => Ok(Vec::new()),
    }
}
