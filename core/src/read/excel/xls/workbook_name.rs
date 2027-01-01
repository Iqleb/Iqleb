use super::{
    directory_entries, entry_name, root_entry_index, split_entries, u32_at, Compound,
    WORKBOOK_NAMES,
};

const RENAMED: u8 = b'~';
const NO_STREAM: u32 = 0xFFFF_FFFF;

#[cfg(test)]
mod tests;

pub(super) fn edits(compound: &Compound<'_>, header: &[u8]) -> Option<Vec<(u64, u8)>> {
    let directory = directory_entries(compound, header)?;
    let entries = split_entries(&directory);
    let names: Vec<Option<String>> = entries.iter().map(|entry| entry_name(entry)).collect();
    let stored: Vec<String> = entries.iter().map(|entry| stored_name(entry)).collect();
    let chain = compound.chain(u32_at(header, 48)?, compound.sectors)?;
    let per_sector = 1usize << (compound.shift - 7);
    let start = |index: usize| {
        compound.sector_offset(chain[index / per_sector]) + (index % per_sector) as u64 * 128
    };
    let chosen = WORKBOOK_NAMES
        .iter()
        .find_map(|wanted| Some((*wanted, root_entry_index(&entries, wanted)?)));
    let is_workbook = |name: &str| {
        WORKBOOK_NAMES
            .iter()
            .any(|wanted| name.eq_ignore_ascii_case(wanted))
    };
    let decoys = (0..entries.len()).filter(|index| {
        Some(*index) != chosen.map(|(_, chosen)| chosen)
            && (names[*index].as_deref().is_some_and(is_workbook) || is_workbook(&stored[*index]))
    });
    let mut edits: Vec<(u64, u8)> = decoys.map(|index| (start(index), RENAMED)).collect();
    if let Some((wanted, index)) = chosen {
        let current = names[index].as_deref().unwrap_or_default();
        edits.extend(
            wanted
                .bytes()
                .zip(current.bytes())
                .enumerate()
                .filter(|(_, (right, wrong))| right != wrong)
                .map(|(at, (right, _))| (start(index) + at as u64 * 2, right)),
        );
    }
    if let Some((_, index)) = chosen.filter(|(_, index)| {
        *index != 0 && !root_level(&entries).is_some_and(|level| level.contains(index))
    }) {
        let links = [
            (0, 68, NO_STREAM),
            (0, 72, NO_STREAM),
            (0, 76, index as u32),
            (index, 68, NO_STREAM),
            (index, 72, NO_STREAM),
            (index, 76, NO_STREAM),
        ];
        for (entry, at, id) in links {
            for (byte, value) in id.to_le_bytes().into_iter().enumerate() {
                edits.push((start(entry) + (at + byte) as u64, value));
            }
        }
    }
    Some(edits)
}

fn stored_name(entry: &[u8]) -> String {
    let field = &entry[..64];
    let decoded = match field {
        [0xEF, 0xBB, 0xBF, rest @ ..] => String::from_utf8_lossy(rest).into_owned(),
        [0xFE, 0xFF, rest @ ..] => utf16(rest, u16::from_be_bytes),
        [0xFF, 0xFE, rest @ ..] => utf16(rest, u16::from_le_bytes),
        _ => utf16(field, u16::from_le_bytes),
    };
    decoded.split('\0').next().unwrap_or_default().to_owned()
}

fn utf16(bytes: &[u8], unit: fn([u8; 2]) -> u16) -> String {
    let units: Vec<u16> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| unit([pair[0], pair[1]]))
        .collect();
    String::from_utf16_lossy(&units)
}

fn root_level(entries: &[&[u8]]) -> Option<Vec<usize>> {
    let mut seen = std::collections::HashSet::new();
    let mut level = Vec::new();
    let mut pending = vec![(0, false)];
    while let Some((id, top)) = pending.pop() {
        if id == NO_STREAM {
            continue;
        }
        let entry = entries.get(id as usize)?;
        if !seen.insert(id) {
            return None;
        }
        if top {
            level.push(id as usize);
        }
        pending.extend([
            (u32_at(entry, 68)?, top),
            (u32_at(entry, 72)?, top),
            (u32_at(entry, 76)?, id == 0),
        ]);
    }
    Some(level)
}
