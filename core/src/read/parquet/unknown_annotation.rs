use parquet::file::metadata::{ParquetMetaData, ParquetMetaDataReader};
use std::collections::HashSet;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::ops::Range;

const CONVERTED_TYPE: i16 = 6;
const LOGICAL_TYPE: i16 = 10;
const NAME: i16 = 4;
const NUM_CHILDREN: i16 = 5;
const CONVERTED_NA: i64 = 24;
const CONVERTED_INTERVAL: i64 = 21;
const LOGICAL_UNKNOWN: [u8; 3] = [0xBC, 0, 0];
const STRUCT: u8 = 12;

#[cfg(test)]
thread_local! {
    pub(super) static ANNOTATION_STEPS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

struct Cursor<'a> {
    buf: &'a [u8],
    pos: usize,
}

impl Cursor<'_> {
    fn byte(&mut self) -> Option<u8> {
        let byte = *self.buf.get(self.pos)?;
        self.pos += 1;
        Some(byte)
    }

    fn varint(&mut self) -> Option<u64> {
        let mut value = 0u64;
        for shift in (0..64).step_by(7) {
            let byte = self.byte()?;
            value |= u64::from(byte & 0x7F) << shift;
            if byte & 0x80 == 0 {
                return Some(value);
            }
        }
        None
    }

    fn skip(&mut self, kind: u8, depth: u8) -> Option<()> {
        match kind {
            1 | 2 => {}
            3 => self.pos += 1,
            4..=6 => {
                self.varint()?;
            }
            7 => self.pos += 8,
            8 => self.pos += self.varint()? as usize,
            STRUCT if depth < 8 => loop {
                let header = self.byte()?;
                if header == 0 {
                    break;
                }
                if header >> 4 == 0 {
                    self.varint()?;
                }
                self.skip(header & 0x0F, depth + 1)?;
            },
            _ => return None,
        }
        (self.pos <= self.buf.len()).then_some(())
    }
}

fn unzigzag(value: u64) -> i64 {
    (value >> 1) as i64 ^ -((value & 1) as i64)
}

fn footer_bytes(file: &mut File) -> Option<Vec<u8>> {
    let len = file.metadata().ok()?.len();
    let mut trailer = [0u8; 8];
    file.seek(SeekFrom::Start(len.checked_sub(8)?)).ok()?;
    file.read_exact(&mut trailer).ok()?;
    let size = u64::from(u32::from_le_bytes(trailer[..4].try_into().ok()?));
    if trailer[4..] != *b"PAR1" {
        return None;
    }
    file.seek(SeekFrom::Start(len.checked_sub(8 + size)?))
        .ok()?;
    let mut footer = Vec::new();
    file.by_ref().take(size).read_to_end(&mut footer).ok()?;
    (footer.len() as u64 == size).then_some(footer)
}

struct Element {
    name: String,
    children: u64,
    interval: bool,
}

fn element(cursor: &mut Cursor<'_>, out: &mut Vec<u8>) -> Option<Element> {
    let start = cursor.pos;
    let mut fields: Vec<(i16, u8, Range<usize>)> = Vec::new();
    let mut last = 0i16;
    loop {
        let header = cursor.byte()?;
        if header == 0 {
            break;
        }
        last = match header >> 4 {
            0 => unzigzag(cursor.varint()?) as i16,
            delta => last + i16::from(delta),
        };
        let from = cursor.pos;
        cursor.skip(header & 0x0F, 0)?;
        fields.push((last, header & 0x0F, from..cursor.pos));
    }
    let value = |id: i16| {
        fields
            .iter()
            .find(|field| field.0 == id)
            .map(|field| &field.2)
    };
    let integer = |id: i16| {
        let range = value(id)?;
        Cursor {
            buf: &cursor.buf[range.clone()],
            pos: 0,
        }
        .varint()
        .map(unzigzag)
    };
    let converted = integer(CONVERTED_TYPE);
    let unknown =
        value(LOGICAL_TYPE).is_some_and(|range| cursor.buf[range.clone()] == LOGICAL_UNKNOWN);
    let name = value(NAME).and_then(|range| {
        let mut text = Cursor {
            buf: &cursor.buf[range.clone()],
            pos: 0,
        };
        let len = text.varint()? as usize;
        let bytes = text.buf.get(text.pos..text.pos.checked_add(len)?)?;
        Some(String::from_utf8_lossy(bytes).into_owned())
    });
    let info = Element {
        name: name.unwrap_or_default(),
        children: integer(NUM_CHILDREN).map_or(0, |n| n.max(0) as u64),
        interval: converted == Some(CONVERTED_INTERVAL) && unknown,
    };
    let repaired = converted == Some(CONVERTED_NA) || unknown;
    if !repaired {
        out.extend_from_slice(&cursor.buf[start..cursor.pos]);
        return Some(info);
    }
    let mut last = 0i16;
    let mut emit = |out: &mut Vec<u8>, id: i16, kind: u8, bytes: &[u8]| {
        let delta = u8::try_from(id - last)
            .ok()
            .filter(|delta| (1..=15).contains(delta))?;
        out.push(delta << 4 | kind);
        last = id;
        out.extend_from_slice(bytes);
        Some(())
    };
    for (id, kind, range) in fields.iter().filter(|field| field.0 != CONVERTED_TYPE) {
        emit(out, *id, *kind, &cursor.buf[range.clone()])?;
    }
    if value(LOGICAL_TYPE).is_none() {
        emit(out, LOGICAL_TYPE, STRUCT, &LOGICAL_UNKNOWN)?;
    }
    out.push(0);
    Some(info)
}

fn rewritten(footer: &[u8]) -> Option<(Vec<u8>, Vec<String>)> {
    let mut cursor = Cursor {
        buf: footer,
        pos: 0,
    };
    if cursor.byte()? != 0x15 {
        return None;
    }
    cursor.varint()?;
    if cursor.byte()? != 0x19 {
        return None;
    }
    let head = cursor.byte()?;
    let count = match head >> 4 {
        15 => cursor.varint()?,
        short => u64::from(short),
    };
    if head & 0x0F != STRUCT {
        return None;
    }
    let mut out = footer[..cursor.pos].to_vec();
    let mut ignored = Vec::new();
    let mut seen = HashSet::new();
    let mut open: Vec<u64> = Vec::new();
    let mut top = String::new();
    for index in 0..count {
        let info = element(&mut cursor, &mut out)?;
        if index > 0 {
            while open.last() == Some(&0) {
                open.pop();
            }
            if open.len() == 1 {
                top = info.name.clone();
            }
            *open.last_mut()? -= 1;
        }
        if info.children > 0 {
            open.push(info.children);
        }
        #[cfg(test)]
        ANNOTATION_STEPS.with(|steps| steps.set(steps.get() + 1));
        if info.interval && seen.insert(top.clone()) {
            ignored.push(top.clone());
        }
    }
    out.extend_from_slice(&footer[cursor.pos..]);
    (out != footer).then_some((out, ignored))
}

pub(super) fn decode(
    file: &mut File,
) -> Option<(parquet::errors::Result<ParquetMetaData>, Vec<String>)> {
    let (footer, ignored) = rewritten(&footer_bytes(file)?)?;
    Some((ParquetMetaDataReader::decode_metadata(&footer), ignored))
}
