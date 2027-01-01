use super::super::{is_formula, Stream, EOF};
use super::walk::{body, header, put, Header, SKIPPED};
use super::{Refusal, TOKENS_AT};
use crate::read::guard::{charged_vec, Budget};

const FIXED: usize = 16;
const BOF_RECORD: u16 = 0x0809;
const PLAIN_FORMULA: u16 = 0x0006;
const NUMBER: u16 = 0x0203;
const LABEL: u16 = 0x0204;
const BOOL_ERR: u16 = 0x0205;
const STRING: u16 = 0x0207;
const ARRAY: u16 = 0x0221;
const SHARED: u16 = 0x04BC;
const SKIPPABLE: [u16; 6] = [ARRAY, 0x0021, SHARED, 0x0236, 0x0037, 0x0036];
const TEXT: u8 = 0;
const BOOLEAN: u8 = 1;
const ERROR: u8 = 2;
const EMPTY: u8 = 3;
const LABEL_HEAD: usize = 6;
const EDITS_PER_RECORD: usize = 16;
pub(super) const FIRST_ROOM: usize = 256;
const STAGE: &str = "repairing short Excel records";

type Edits = Vec<(u64, u8)>;

#[cfg(test)]
thread_local! {
    pub(super) static ALIGNMENT_STEPS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

fn refusal(record: &Header, why: &str) -> String {
    format!(
        "invalid-data: the FORMULA record with id {:#06x} at offset {} of the workbook stream is {} bytes long, {why}; re-save the workbook in a spreadsheet application",
        record.kind, record.start, record.length
    )
}

fn text(stream: &mut Stream<'_>, record: &Header, body: &[u8]) -> Option<Result<Edits, String>> {
    stream.position = record.end();
    let mut next = header(stream)?;
    if SKIPPABLE.contains(&next.kind) {
        stream.position = next.end();
        next = header(stream)?;
    }
    if next.kind != STRING {
        return Some(Err(refusal(
            record,
            "holds a text result that no STRING record follows, so its cell cannot be read",
        )));
    }
    let label = LABEL_HEAD + next.length;
    let label_start = next.end() - 4 - label as u64;
    let filler = label_start - record.data;
    if label > usize::from(u16::MAX) || filler > u64::from(u16::MAX) {
        return Some(Err(refusal(
            record,
            "holds a text result whose STRING record is too long to be read as a LABEL record",
        )));
    }
    let mut edits = Vec::new();
    put(stream, &mut edits, record.start, &SKIPPED.to_le_bytes())?;
    put(
        stream,
        &mut edits,
        record.start + 2,
        &(filler as u16).to_le_bytes(),
    )?;
    put(stream, &mut edits, label_start, &LABEL.to_le_bytes())?;
    put(
        stream,
        &mut edits,
        label_start + 2,
        &(label as u16).to_le_bytes(),
    )?;
    put(stream, &mut edits, label_start + 4, &body[..LABEL_HEAD])?;
    Some(Ok(edits))
}

fn repair(stream: &mut Stream<'_>, record: &Header) -> Option<Result<Edits, String>> {
    if record.length < FIXED {
        return Some(Err(refusal(
            record,
            "shorter than the 16 bytes that hold a formula cell's position, format and cached result, so its cell cannot be read",
        )));
    }
    let body = body(stream, record)?;
    let mut edits = Vec::new();
    let result = &body[6..14];
    let kind = if result[6..] != [0xFF, 0xFF] {
        NUMBER
    } else {
        match result[0] {
            TEXT => return text(stream, record, &body),
            BOOLEAN | ERROR => {
                put(
                    stream,
                    &mut edits,
                    record.data + 6,
                    &[result[2], u8::from(result[0] == ERROR)],
                )?;
                BOOL_ERR
            }
            EMPTY => {
                put(stream, &mut edits, record.data + 6, &[0, 0])?;
                LABEL
            }
            _ => return Some(Ok(edits)),
        }
    };
    put(stream, &mut edits, record.start, &kind.to_le_bytes())?;
    Some(Ok(edits))
}

fn aligned(stream: &mut Stream<'_>, boundary: &mut u64, to: u64) -> bool {
    while *boundary < to {
        stream.position = *boundary;
        let Some(record) = header(stream) else {
            return false;
        };
        #[cfg(test)]
        ALIGNMENT_STEPS.set(ALIGNMENT_STEPS.get() + 1);
        if record.end() > to {
            break;
        }
        *boundary = record.end();
    }
    *boundary == to
}

pub(super) fn make_room(edits: &mut Edits, budget: &Budget) -> Result<(), Refusal> {
    if edits.capacity() - edits.len() >= EDITS_PER_RECORD {
        return Ok(());
    }
    let target = (edits.len() + EDITS_PER_RECORD)
        .max(edits.capacity() * 2)
        .max(FIRST_ROOM);
    let mut grown = charged_vec::<(u64, u8)>(budget, STAGE, target as u64)
        .map_err(Refusal::Memory)?
        .keep_charged_for_the_whole_conversion();
    grown.append(edits);
    *edits = grown;
    Ok(())
}

pub(super) fn edits(
    stream: &mut Stream<'_>,
    sheets: &[u64],
    globals_end: u64,
    alternate_ids: bool,
    edits: &mut Edits,
    budget: &Budget,
) -> Result<(), Refusal> {
    let mut sheets = sheets.to_vec();
    sheets.sort_unstable();
    let mut read = (0, globals_end);
    let mut boundary = 0;
    for sheet in sheets {
        let inside = sheet < read.1;
        if inside && !aligned(stream, &mut boundary, sheet) {
            continue;
        }
        let mut end = sheet;
        stream.position = sheet;
        let mut opened = false;
        let mut depth = 0usize;
        while let Some(record) = header(stream) {
            end = record.end();
            if depth > 0 {
                match record.kind {
                    BOF_RECORD => depth += 1,
                    EOF => depth -= 1,
                    _ => {}
                }
                stream.position = record.end();
                continue;
            }
            if record.kind == BOF_RECORD {
                if opened {
                    depth += 1;
                } else {
                    opened = true;
                }
            }
            if record.kind == EOF {
                break;
            }
            if (record.kind == PLAIN_FORMULA || alternate_ids && is_formula(record.kind))
                && record.length < TOKENS_AT
            {
                make_room(edits, budget)?;
                match repair(stream, &record) {
                    Some(Ok(found)) => edits.extend(found),
                    Some(Err(message)) => return Err(message.into()),
                    None => {}
                }
            }
            stream.position = record.end();
        }
        if !inside {
            read = (sheet, end);
            boundary = sheet;
        }
    }
    Ok(())
}
