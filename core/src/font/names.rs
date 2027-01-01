use std::collections::HashSet;

use super::bytes::Reader;

#[cfg(test)]
mod tests;

#[cfg(test)]
thread_local! {
    static STEPS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

const MAX_NAME_CHARS: usize = 4096;
const MAX_DECODED_BYTES: usize = 2 * u16::MAX as usize;
const WINDOWS_US_ENGLISH: u16 = 0x0409;
const MACINTOSH_ENGLISH: u16 = 0;

pub(super) const FAMILY: u16 = 1;
pub(super) const STYLE: u16 = 2;
pub(super) const LICENSE: u16 = 13;
pub(super) const TYPOGRAPHIC_FAMILY: u16 = 16;
pub(super) const TYPOGRAPHIC_STYLE: u16 = 17;

struct Record {
    platform: u16,
    language: u16,
    id: u16,
    utf16: bool,
    range: (usize, usize),
}

fn records(table: &[u8]) -> Vec<Record> {
    let mut reader = Reader::new(table);
    let (Ok(_), Ok(count), Ok(base)) = (reader.u16(), reader.u16(), reader.u16()) else {
        return Vec::new();
    };
    let mut found = Vec::new();
    for _ in 0..count {
        let (Ok(platform), Ok(encoding), Ok(language), Ok(id), Ok(length), Ok(offset)) = (
            reader.u16(),
            reader.u16(),
            reader.u16(),
            reader.u16(),
            reader.u16(),
            reader.u16(),
        ) else {
            break;
        };
        let utf16 = match (platform, encoding) {
            (0, _) | (3, 0 | 1 | 10) => true,
            (1, 0) => false,
            _ => continue,
        };
        let start = usize::from(base) + usize::from(offset);
        let end = start + usize::from(length);
        if end <= table.len() {
            found.push(Record {
                platform,
                language,
                id,
                utf16,
                range: (start, end),
            });
        }
    }
    found
}

fn decode(bytes: &[u8], utf16: bool) -> Option<String> {
    let text: String = if utf16 {
        let units = bytes.as_chunks::<2>().0.iter().map(|pair| {
            #[cfg(test)]
            STEPS.with(|steps| steps.set(steps.get() + 1));
            u16::from_be_bytes(*pair)
        });
        char::decode_utf16(units)
            .take(MAX_NAME_CHARS)
            .collect::<Result<_, _>>()
            .ok()?
    } else {
        let bytes = &bytes[..bytes.len().min(MAX_NAME_CHARS)];
        bytes
            .is_ascii()
            .then(|| bytes.iter().copied().map(char::from).collect())?
    };
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_owned())
}

pub(super) fn name(table: &[u8], ids: &[u16]) -> Option<String> {
    let found = records(table);
    let mut tried = HashSet::new();
    let mut left = MAX_DECODED_BYTES;
    ids.iter().find_map(|id| {
        let mut candidates: Vec<&Record> = found.iter().filter(|r| r.id == *id).collect();
        candidates.sort_by_key(|record| match record.platform {
            3 => (0, record.language != WINDOWS_US_ENGLISH),
            0 => (1, false),
            _ => (2, record.language != MACINTOSH_ENGLISH),
        });
        candidates.into_iter().find_map(|record| {
            let bytes = &table[record.range.0..record.range.1];
            if bytes.len() > left || !tried.insert((record.utf16, record.range)) {
                return None;
            }
            left -= bytes.len();
            decode(bytes, record.utf16)
        })
    })
}
