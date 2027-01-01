use super::super::{skip, u16_at, u32_at, Stream, CONTINUE, SST};
use super::walk;
use crate::read::dimensions::{latin1_utf8_len, utf16_utf8_len};

const MAX_RECORD: usize = u16::MAX as usize;
pub(super) const MAX_CONTINUATIONS: usize = 32_768;
const MAX_CONTINUATIONS_TEXT: &str = "32,768";

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Step {
    Skip,
    Take,
    Crowded,
}

pub(super) fn step(kind: u16, taken: usize) -> Step {
    match kind {
        SST => Step::Take,
        CONTINUE if taken == 0 => Step::Skip,
        CONTINUE if taken > MAX_CONTINUATIONS => Step::Crowded,
        CONTINUE => Step::Take,
        _ => Step::Skip,
    }
}

pub(super) fn lengths(stream: &mut Stream<'_>) -> Result<Vec<u64>, String> {
    let mut segments: Vec<Vec<u8>> = Vec::new();
    let mut starts: Vec<u64> = Vec::new();
    let mut lengths = Vec::new();
    let mut crowded = false;
    let mut continued = 0usize;
    let mut cut = None;
    let mut miscount = None;
    let mut finish = |segments: &mut Vec<Vec<u8>>, starts: &mut Vec<u64>| {
        let mut at = None;
        match string_bytes(segments, &mut at) {
            Some(found) => {
                let declared = u32_at(&segments[0], 4);
                if declared != Some(found.len() as u32) && miscount.is_none() {
                    miscount = declared.map(|declared| (declared, found.len()));
                }
                lengths = found;
            }
            None if cut.is_none() => {
                cut = at.map(|index| (index, starts[index], segments[index].len()));
            }
            None => {}
        }
        segments.clear();
        starts.clear();
    };
    walk(stream, 0, |stream, kind, length| {
        if kind != CONTINUE || segments.is_empty() {
            finish(&mut segments, &mut starts);
        }
        let taken = if segments.is_empty() {
            0
        } else {
            continued + 1
        };
        match step(kind, taken) {
            Step::Skip => {}
            Step::Crowded => {
                crowded = true;
                return None;
            }
            Step::Take => {
                continued += usize::from(kind == CONTINUE);
                let mut data = vec![0; length.min(MAX_RECORD)];
                starts.push(stream.position - 4);
                stream.read(&mut data)?;
                segments.push(data);
            }
        }
        Some(())
    });
    finish(&mut segments, &mut starts);
    if let Some((index, start, length)) = cut {
        let (name, id) = if index == 0 {
            ("SST", SST)
        } else {
            ("CONTINUE", CONTINUE)
        };
        return Err(format!(
            "the {name} record with id {id:#06x} at offset {start} of the workbook stream is {length} bytes long, shorter than the string header it starts, so the workbook cannot be read; re-save the workbook in a spreadsheet application"
        ));
    }
    if let Some((declared, found)) = miscount {
        return Err(format!(
            "its shared string table declares {declared} unique strings but holds {found}, so the workbook cannot be read; re-save the workbook in a spreadsheet application"
        ));
    }
    if crowded {
        return Err(format!(
            "its shared string tables are followed by more than {MAX_CONTINUATIONS_TEXT} CONTINUE records, more than Iqleb reads"
        ));
    }
    Ok(lengths)
}

pub(super) fn label_bytes(body: &[u8], lengths: &[u64]) -> u64 {
    u32_at(body, 6)
        .and_then(|index| lengths.get(index as usize))
        .copied()
        .unwrap_or(0)
}

pub(super) fn past_table(body: &[u8], lengths: &[u64]) -> Option<u32> {
    u32_at(body, 6).filter(|index| !lengths.is_empty() && *index as usize >= lengths.len())
}

fn header_cut(data: &[u8], position: usize) -> bool {
    let left = data.len() - position;
    let flags = data.get(position + 2).copied().unwrap_or(0);
    left >= 3 && left < 3 + 2 * usize::from(flags & 0x8 != 0) + 4 * usize::from(flags & 0x4 != 0)
}

pub(super) fn string_bytes(segments: &[Vec<u8>], cut: &mut Option<usize>) -> Option<Vec<u64>> {
    if segments.first()?.len() < 8 {
        return None;
    }
    let mut lengths = Vec::new();
    let (mut segment, mut position) = (0, 8);
    loop {
        while position == segments[segment].len() {
            if segment + 1 == segments.len() {
                return Some(lengths);
            }
            segment += 1;
            position = 0;
        }
        let data = &segments[segment];
        if header_cut(data, position) {
            *cut = Some(segment);
            return None;
        }
        let characters = usize::from(u16_at(data, position)?);
        let flags = *data.get(position + 2)?;
        position += 3;
        let mut runs = 0;
        if flags & 0x8 != 0 {
            runs = usize::from(u16_at(data, position)?);
            position += 2;
        }
        let mut extension = 0;
        if flags & 0x4 != 0 {
            extension = u32_at(data, position)? as usize;
            position += 4;
        }
        let mut wide = flags & 0x1 != 0;
        let (mut remaining, mut bytes) = (characters, 0u64);
        while remaining > 0 {
            let data = &segments[segment];
            let width = 1 + usize::from(wide);
            let taken = remaining.min((data.len() - position) / width);
            let text = &data[position..position + taken * width];
            bytes += if wide {
                utf16_utf8_len(text)
            } else {
                latin1_utf8_len(text)
            };
            position += taken * width;
            remaining -= taken;
            if remaining > 0 {
                let next = segments.get(segment + 1)?;
                wide = next.first()? & 0x1 != 0;
                segment += 1;
                position = 1;
            }
        }
        lengths.push(bytes);
        skip(segments, &mut segment, &mut position, runs * 4 + extension)?;
    }
}
