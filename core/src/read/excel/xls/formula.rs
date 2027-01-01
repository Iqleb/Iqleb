use super::{is_formula, u16_at, Stream, BOF};
use crate::read::guard::Budget;
use crate::IqlebError;

mod names;
mod short;
mod walk;

#[cfg(test)]
mod overrun;
#[cfg(test)]
mod sheet_steps;
#[cfg(test)]
mod staged;
#[cfg(test)]
mod staged_names;
#[cfg(test)]
mod staged_short;
#[cfg(test)]
mod tests;

pub(super) enum Refusal {
    Named(String),
    Memory(IqlebError),
}

impl From<String> for Refusal {
    fn from(message: String) -> Self {
        Refusal::Named(message)
    }
}

const TOKENS_AT: usize = 22;
const COUNT_AT: u64 = 20;
const STRING: u8 = 0x17;
const ATTRIBUTE: u8 = 0x19;
const CHOOSE: u8 = 0x04;

fn token_size(ptg: u8) -> Option<usize> {
    match ptg {
        0x03..=0x16 => Some(1),
        0x01 | 0x02 => Some(5),
        0x19 => Some(4),
        0x1C | 0x1D => Some(2),
        0x1E => Some(3),
        0x1F => Some(9),
        0x20..=0x7F => match 0x20 | ptg & 0x1F {
            0x20 => Some(8),
            0x21 | 0x29 => Some(3),
            0x22 => Some(4),
            0x23 | 0x24 | 0x2A | 0x2C => Some(5),
            0x25 | 0x2B | 0x2D => Some(9),
            0x26..=0x28 | 0x39 | 0x3A | 0x3C => Some(7),
            0x3B | 0x3D => Some(11),
            _ => None,
        },
        _ => None,
    }
}

fn has_wide_string(mut tokens: &[u8]) -> Option<bool> {
    let mut wide = false;
    while let Some(&ptg) = tokens.first() {
        let size = match ptg {
            STRING => {
                let flag = *tokens.get(2)? & 1;
                wide |= flag == 1;
                3 + usize::from(*tokens.get(1)?) * (1 + usize::from(flag))
            }
            ATTRIBUTE if tokens.get(1) == Some(&CHOOSE) => {
                4 + 2 * (usize::from(u16_at(tokens, 2)?) + 1)
            }
            _ => token_size(ptg)?,
        };
        tokens = tokens.get(size..)?;
    }
    Some(wide)
}

fn calamine_size(ptg: u8, after: &[u8], biff5: bool) -> Option<usize> {
    let (reference, area) = if biff5 { (3, 6) } else { (4, 8) };
    match ptg {
        0x01 => Some(4),
        0x03..=0x16 => Some(0),
        0x17 => Some(after.first().map_or(1, |cch| 2 + usize::from(*cch))),
        0x18 => Some(5),
        0x19 => match after.first() {
            Some(0x01 | 0x02 | 0x08 | 0x10 | 0x20 | 0x21 | 0x40 | 0x41) | None => Some(3),
            Some(0x04) => Some(u16_at(after, 1).map_or(3, |count| 5 + 2 * usize::from(count))),
            Some(_) => None,
        },
        0x1C | 0x1D => Some(1),
        0x1E => Some(2),
        0x1F => Some(8),
        0x20..=0x7F => match 0x20 | ptg & 0x1F {
            0x20 => Some(7),
            0x21 => Some(2),
            0x22 => Some(3),
            0x23 => Some(4),
            0x24 => Some(reference),
            0x25 => Some(area),
            0x2A => Some(reference),
            0x2B => Some(area),
            0x39 if ptg != 0x79 => Some(6),
            0x3A | 0x3C => Some(6),
            0x3B | 0x3D => Some(10),
            _ => None,
        },
        _ => None,
    }
}

fn overruns(mut tokens: &[u8], biff5: bool) -> bool {
    while let Some((&ptg, after)) = tokens.split_first() {
        let Some(size) = calamine_size(ptg, after, biff5) else {
            return false;
        };
        match after.get(size..) {
            Some(rest) => tokens = rest,
            None => return true,
        }
    }
    false
}

pub(super) fn edits(stream: &mut Stream<'_>) -> Option<Vec<(u64, u8)>> {
    let mut edits = Vec::new();
    let mut first = true;
    let mut biff5 = false;
    let mut alternate_ids = false;
    while stream.position + 4 <= stream.size {
        let record = walk::header(stream)?;
        if first {
            if record.kind & 0xFF != BOF || record.length < 2 {
                return None;
            }
            let opened = walk::opening(stream, &record)?;
            biff5 = !opened.biff8;
            alternate_ids = opened.alternate_ids;
            first = false;
        } else if (record.kind == 0x0006 || alternate_ids && is_formula(record.kind))
            && record.length >= TOKENS_AT
        {
            let body = walk::body(stream, &record)?;
            let end = TOKENS_AT + usize::from(u16_at(&body, COUNT_AT as usize)?);
            let unreadable = body.get(TOKENS_AT..end).is_none_or(|tokens| {
                overruns(tokens, biff5) || (!biff5 && has_wide_string(tokens) == Some(true))
            });
            if unreadable {
                for offset in COUNT_AT..COUNT_AT + 2 {
                    edits.push((stream.file_offset(record.data + offset)?, 0));
                }
            }
        }
        stream.position = record.end();
    }
    Some(edits)
}

pub(super) fn short_records(
    stream: &mut Stream<'_>,
    budget: &Budget,
) -> Result<Vec<(u64, u8)>, Refusal> {
    let Some(globals) = names::globals(stream)? else {
        return Ok(Vec::new());
    };
    let mut edits = globals.edits;
    short::edits(
        stream,
        &globals.sheets,
        globals.end,
        globals.alternate_ids,
        &mut edits,
        budget,
    )?;
    Ok(edits)
}
