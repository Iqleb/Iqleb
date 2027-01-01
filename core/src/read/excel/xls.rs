use std::collections::HashMap;
use std::io::{BufReader, Read, Seek, SeekFrom, Write};
use std::path::Path;

use super::super::guard::Budget;
use crate::{Detail, IqlebError, Ours};

mod bare;
mod continued;
mod direction;
mod encrypted;
mod epoch;
mod formula;
mod guard;
mod index;
mod records;
mod source;
mod workbook_name;

pub(super) use bare::describe as describe_bare_stream;
pub(super) use continued::restore as restore_long_strings;
pub(super) use direction::right_to_left;
pub(super) use encrypted::is_encrypted;
pub(super) use epoch::restore as restore_epoch_dates;
pub(super) use index::Index;
#[cfg(test)]
pub(crate) use index::OPENS as INDEX_OPENS;

use source::Source;

const MAX_SECTOR_BYTES: usize = 1 << 12;
const MAX_RECORD_BYTES: u64 = u16::MAX as u64;
const MAX_PREALLOCATED_BYTES: usize = 1 << 20;

const SST: u16 = 0x00FC;
const CONTINUE: u16 = 0x003C;
const EOF: u16 = 0x000A;
const BOF: u16 = 0x09;
const CODEPAGE: u16 = 0x0042;
const FORMAT: u16 = 0x041E;
const XF: u16 = 0x00E0;
const BIFF5: u16 = 0x0500;
const BIFF8: u16 = 0x0600;
const FORMAT_SLOTS: std::ops::RangeInclusive<u16> = 164..=382;
const DOUBLE_BYTE: [u16; 9] = [932, 936, 949, 950, 1361, 10001, 10002, 10003, 10008];
const UNREADABLE: [u16; 32] = [
    437, 500, 708, 709, 710, 720, 737, 775, 850, 852, 855, 857, 858, 860, 861, 862, 863, 864, 865,
    869, 875, 10004, 10005, 10006, 10007, 10010, 10021, 10029, 10079, 10081, 10082, 20127,
];
const STRING_FIELDS: [(u16, usize, usize); 4] = [
    (0x0204, 6, 2),
    (0x00D6, 6, 2),
    (0x0085, 6, 1),
    (0x0207, 0, 2),
];
const MINI_STREAM_CUTOFF: u64 = 4096;
const MINI_SHIFT: u32 = 6;
const FIRST_SPECIAL_SECTOR: u32 = 0xFFFF_FFFA;
const WORKBOOK_NAMES: [&str; 2] = ["Workbook", "Book"];

fn u16_at(bytes: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(bytes.get(at..at + 2)?.try_into().ok()?))
}

fn is_early(bof: u16, version: u16) -> bool {
    bof != 0x0809 || matches!(version, 0x0002 | 0x0200 | 0x0007 | 0x0300 | 0x0400)
}

fn is_formula(kind: u16) -> bool {
    matches!(kind, 0x0006 | 0x0206 | 0x0406)
}

fn u32_at(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

fn is_high_surrogate(unit: u16) -> bool {
    (0xD800..0xDC00).contains(&unit)
}

fn is_low_surrogate(unit: u16) -> bool {
    (0xDC00..0xE000).contains(&unit)
}

struct Compound<'a> {
    file: &'a Source,
    shift: u32,
    sectors: u64,
    fat: Vec<u32>,
}

impl Compound<'_> {
    fn sector_offset(&self, id: u32) -> u64 {
        (u64::from(id) + 1) << self.shift
    }

    fn read_sector(&self, id: u32) -> Option<Vec<u8>> {
        let mut sector = vec![0; (1usize << self.shift).min(MAX_SECTOR_BYTES)];
        let mut file = self.file;
        file.seek(SeekFrom::Start(self.sector_offset(id))).ok()?;
        file.read_exact(&mut sector).ok()?;
        Some(sector)
    }

    fn chain(&self, start: u32, count: u64) -> Option<Vec<u32>> {
        follow(&self.fat, start, count.min(self.sectors))
    }
}

fn follow(table: &[u32], start: u32, limit: u64) -> Option<Vec<u32>> {
    let mut chain = Vec::new();
    let mut id = start;
    while id < FIRST_SPECIAL_SECTOR {
        if chain.len() as u64 >= limit || id as usize >= table.len() {
            return None;
        }
        chain.push(id);
        id = table[id as usize];
    }
    Some(chain)
}

fn open_compound(file: &Source, length: u64) -> Option<(Compound<'_>, Vec<u8>)> {
    let mut header = vec![0; 512];
    let mut reader = file;
    reader.seek(SeekFrom::Start(0)).ok()?;
    reader.read_exact(&mut header).ok()?;
    let shift = u32::from(u16_at(&header, 30)?);
    if shift != 9 && shift != 12 {
        return None;
    }
    let mut compound = Compound {
        file,
        shift,
        sectors: length >> shift,
        fat: Vec::new(),
    };
    let mut fat_sectors: Vec<u32> = (0..109)
        .filter_map(|i| u32_at(&header, 76 + i * 4))
        .filter(|id| *id < FIRST_SPECIAL_SECTOR)
        .collect();
    let mut next = u32_at(&header, 68)?;
    let mut hops = 0;
    while next < FIRST_SPECIAL_SECTOR && (fat_sectors.len() as u64) < compound.sectors {
        hops += 1;
        if hops > compound.sectors {
            return None;
        }
        let sector = compound.read_sector(next)?;
        let entries = (1usize << shift) / 4 - 1;
        fat_sectors.extend(
            (0..entries)
                .filter_map(|i| u32_at(&sector, i * 4))
                .filter(|id| *id < FIRST_SPECIAL_SECTOR),
        );
        next = u32_at(&sector, entries * 4)?;
    }
    for id in fat_sectors.into_iter().take(compound.sectors as usize) {
        let sector = compound.read_sector(id)?;
        compound.fat.extend(
            sector
                .as_chunks::<4>()
                .0
                .iter()
                .filter_map(|c| u32_at(c, 0)),
        );
    }
    Some((compound, header))
}

fn directory_entries(compound: &Compound<'_>, header: &[u8]) -> Option<Vec<u8>> {
    let mut directory = Vec::new();
    for id in compound.chain(u32_at(header, 48)?, compound.sectors)? {
        directory.extend(compound.read_sector(id)?);
    }
    Some(directory)
}

fn split_entries(directory: &[u8]) -> Vec<&[u8]> {
    directory
        .as_chunks::<128>()
        .0
        .iter()
        .map(|entry| entry.as_slice())
        .collect()
}

fn workbook_entry<'a>(entries: &[&'a [u8]]) -> Option<&'a [u8]> {
    named_entry(entries, &WORKBOOK_NAMES)
}

fn entry_name(entry: &[u8]) -> Option<String> {
    let length = u16_at(entry, 64).unwrap_or(0);
    if !length.is_multiple_of(2) {
        return None;
    }
    let units = usize::from(length) / 2;
    let name: Vec<u16> = (0..units.saturating_sub(1))
        .filter_map(|i| u16_at(entry, i * 2))
        .collect();
    String::from_utf16(&name).ok()
}

fn nested(entries: &[&[u8]]) -> Vec<bool> {
    let mut nested = vec![false; entries.len()];
    let mut pending: Vec<u32> = entries
        .iter()
        .filter(|entry| entry[66] == 1)
        .filter_map(|entry| u32_at(entry, 76))
        .collect();
    while let Some(id) = pending.pop() {
        let Some(entry) = entries.get(id as usize).filter(|_| id != 0) else {
            continue;
        };
        if std::mem::replace(&mut nested[id as usize], true) {
            continue;
        }
        pending.extend([u32_at(entry, 68), u32_at(entry, 72)].into_iter().flatten());
    }
    nested
}

#[cfg(test)]
thread_local! {
    static ENTRY_STEPS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

fn root_entry_index(entries: &[&[u8]], wanted: &str) -> Option<usize> {
    #[cfg(test)]
    ENTRY_STEPS.with(|steps| steps.set(steps.get() + entries.len() as u64));
    let nested = nested(entries);
    let named = |matches: fn(&str, &str) -> bool| {
        entries.iter().enumerate().position(|(index, entry)| {
            !nested[index] && entry_name(entry).is_some_and(|name| matches(&name, wanted))
        })
    };
    named(|name, wanted| name == wanted).or_else(|| named(str::eq_ignore_ascii_case))
}

fn named_entry<'a>(entries: &[&'a [u8]], names: &[&str]) -> Option<&'a [u8]> {
    names
        .iter()
        .find_map(|wanted| root_entry_index(entries, wanted).map(|index| entries[index]))
}

fn workbook_chain(
    compound: &Compound<'_>,
    header: &[u8],
    length: u64,
) -> Option<(Vec<u64>, u32, u64)> {
    let directory = directory_entries(compound, header)?;
    let entries = split_entries(&directory);
    let stream = workbook_entry(&entries)?;
    let size = u64::from(u32_at(stream, 120)?);
    if size > length {
        return None;
    }
    let start = u32_at(stream, 116)?;
    if size >= MINI_STREAM_CUTOFF {
        let chain = compound.chain(start, size.div_ceil(1 << compound.shift))?;
        let offsets = chain.into_iter().map(|id| compound.sector_offset(id));
        return Some((offsets.collect(), compound.shift, size));
    }
    let root = entries.first()?;
    let root_chain = compound.chain(
        u32_at(root, 116)?,
        u64::from(u32_at(root, 120)?).div_ceil(1 << compound.shift),
    )?;
    let mut mini_fat = Vec::new();
    let mini_sectors = u64::from(u32_at(header, 64)?);
    for id in compound.chain(u32_at(header, 60)?, mini_sectors)? {
        mini_fat.extend(
            compound
                .read_sector(id)?
                .as_chunks::<4>()
                .0
                .iter()
                .filter_map(|c| u32_at(c, 0)),
        );
    }
    let offsets = follow(&mini_fat, start, size.div_ceil(1 << MINI_SHIFT))?
        .into_iter()
        .map(|mini| {
            let at = u64::from(mini) << MINI_SHIFT;
            let sector = *root_chain.get((at >> compound.shift) as usize)?;
            Some(compound.sector_offset(sector) + (at & ((1 << compound.shift) - 1)))
        })
        .collect::<Option<Vec<_>>>()?;
    Some((offsets, MINI_SHIFT, size))
}

struct Stream<'a> {
    reader: BufReader<&'a Source>,
    chain: &'a [u64],
    shift: u32,
    size: u64,
    position: u64,
    at: Option<u64>,
}

impl Stream<'_> {
    fn file_offset(&self, position: u64) -> Option<u64> {
        let start = *self.chain.get((position >> self.shift) as usize)?;
        Some(start + (position & ((1 << self.shift) - 1)))
    }

    fn read(&mut self, buffer: &mut [u8]) -> Option<()> {
        if self.position + buffer.len() as u64 > self.size {
            return None;
        }
        let mut done = 0;
        while done < buffer.len() {
            let offset = self.file_offset(self.position)?;
            let room = (1u64 << self.shift) - (self.position & ((1 << self.shift) - 1));
            let take = (buffer.len() - done).min(room as usize);
            match self.at {
                Some(at) => self.reader.seek_relative(offset as i64 - at as i64).ok()?,
                None => {
                    self.reader.seek(SeekFrom::Start(offset)).ok()?;
                }
            }
            self.reader
                .read_exact(&mut buffer[done..done + take])
                .ok()?;
            self.at = Some(offset + take as u64);
            self.position += take as u64;
            done += take;
        }
        Some(())
    }
}

fn sst_segments(stream: &mut Stream<'_>) -> Option<(u64, Vec<Vec<u8>>)> {
    let mut header = [0; 4];
    let mut segments = Vec::new();
    let mut first = 0;
    while stream.position + 4 <= stream.size {
        let start = stream.position;
        stream.read(&mut header)?;
        let kind = u16_at(&header, 0)?;
        let length = u64::from(u16_at(&header, 2)?);
        let wanted = if segments.is_empty() {
            kind == SST
        } else {
            kind == CONTINUE
        };
        if wanted {
            if segments.is_empty() {
                first = start;
            }
            let mut data = vec![0; length.min(MAX_RECORD_BYTES) as usize];
            stream.read(&mut data)?;
            segments.push(data);
        } else if !segments.is_empty() {
            return Some((first, segments));
        } else if kind == EOF {
            return None;
        } else {
            stream.position += length;
        }
    }
    (!segments.is_empty()).then_some((first, segments))
}

fn skip(
    segments: &[Vec<u8>],
    segment: &mut usize,
    position: &mut usize,
    mut count: usize,
) -> Option<()> {
    while count > 0 {
        if *position == segments[*segment].len() {
            *segment += 1;
            *position = 0;
            segments.get(*segment)?;
        }
        let step = count.min(segments[*segment].len() - *position);
        *position += step;
        count -= step;
    }
    Some(())
}

fn split_pairs(segments: &[Vec<u8>]) -> Option<Vec<bool>> {
    let mut joins = vec![false; segments.len() - 1];
    if segments[0].len() < 8 {
        return None;
    }
    let (mut segment, mut position) = (0, 8);
    loop {
        while position == segments[segment].len() {
            if segment + 1 == segments.len() {
                return Some(joins);
            }
            segment += 1;
            position = 0;
        }
        let data = &segments[segment];
        let mut remaining = usize::from(u16_at(data, position)?);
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
        while remaining > 0 {
            let data = &segments[segment];
            let width = if wide { 2 } else { 1 };
            let taken = remaining.min((data.len() - position) / width);
            position += taken * width;
            remaining -= taken;
            if remaining > 0 {
                let next = segments.get(segment + 1)?;
                let flag = *next.first()?;
                let ends_in_high = wide
                    && taken > 0
                    && position == data.len()
                    && u16_at(data, position - 2).is_some_and(is_high_surrogate);
                if ends_in_high && flag & 0x1 != 0 && u16_at(next, 1).is_some_and(is_low_surrogate)
                {
                    joins[segment] = true;
                }
                wide = flag & 0x1 != 0;
                segment += 1;
                position = 1;
            }
        }
        skip(segments, &mut segment, &mut position, runs * 4 + extension)?;
    }
}

fn encode(segments: &[Vec<u8>]) -> Option<Vec<u8>> {
    let mut bytes = Vec::new();
    for (index, data) in segments.iter().enumerate() {
        let kind = if index == 0 { SST } else { CONTINUE };
        bytes.extend(kind.to_le_bytes());
        bytes.extend(u16::try_from(data.len()).ok()?.to_le_bytes());
        bytes.extend(data);
    }
    Some(bytes)
}

fn rejoined(segments: &[Vec<u8>], joins: &[bool]) -> Vec<Vec<u8>> {
    segments
        .iter()
        .enumerate()
        .map(|(index, original)| {
            let mut data = Vec::with_capacity((original.len() + 2).min(MAX_PREALLOCATED_BYTES));
            let mut start = 0;
            if index > 0 && joins[index - 1] {
                let previous = &segments[index - 1];
                data.push(original[0]);
                data.extend(&previous[previous.len() - 2..]);
                start = 1;
            }
            let end = original.len()
                - if joins.get(index) == Some(&true) {
                    2
                } else {
                    0
                };
            data.extend(&original[start..end]);
            data
        })
        .collect()
}

fn surrogate_edits(stream: &mut Stream<'_>) -> Option<Vec<(u64, u8)>> {
    let (first, segments) = sst_segments(stream)?;
    let joins = split_pairs(&segments)?;
    let before = encode(&segments)?;
    let after = encode(&rejoined(&segments, &joins))?;
    before
        .iter()
        .zip(&after)
        .enumerate()
        .filter(|(_, (old, new))| old != new)
        .map(|(index, (_, new))| Some((stream.file_offset(first + index as u64)?, *new)))
        .collect()
}

fn codepage_record(stream: &mut Stream<'_>) -> Option<(u16, u16, u64)> {
    let mut header = [0; 4];
    let mut version = None;
    while stream.position + 4 <= stream.size {
        stream.read(&mut header)?;
        let kind = u16_at(&header, 0)?;
        let length = u64::from(u16_at(&header, 2)?);
        if version.is_none() {
            if kind & 0xFF != BOF || length < 2 {
                return None;
            }
            let mut data = [0; 2];
            stream.read(&mut data)?;
            version = Some(u16::from_le_bytes(data));
            stream.position += length - 2;
        } else if kind == CODEPAGE && length == 2 {
            let at = stream.position;
            let mut data = [0; 2];
            stream.read(&mut data)?;
            return Some((version?, u16::from_le_bytes(data), at));
        } else if kind == EOF {
            return None;
        } else {
            stream.position += length;
        }
    }
    None
}

fn read_by_calamine(index: u16) -> bool {
    matches!(index, 5..=8 | 23..=26 | 41..=44 | 63..=66 | 164..=382)
}

fn format_edits(stream: &mut Stream<'_>) -> Option<Vec<(u64, u8)>> {
    let mut header = [0; 4];
    let mut fields = [0; 4];
    let mut used = vec![false; 1 << 16];
    let mut formats = Vec::new();
    let mut xfs = Vec::new();
    let mut first = true;
    while stream.position + 4 <= stream.size {
        stream.read(&mut header)?;
        let kind = u16_at(&header, 0)?;
        let length = u64::from(u16_at(&header, 2)?);
        let data = stream.position;
        if first {
            if kind & 0xFF != BOF || length < 2 {
                return None;
            }
            stream.read(&mut fields[..2])?;
            if !matches!(u16_at(&fields, 0)?, BIFF5 | BIFF8) {
                return Some(Vec::new());
            }
            first = false;
        } else if kind == FORMAT && length >= 2 {
            stream.read(&mut fields[..2])?;
            let index = u16_at(&fields, 0)?;
            used[usize::from(index)] = true;
            if !read_by_calamine(index) {
                formats.push((index, data));
            }
        } else if kind == XF {
            if length < 4 {
                return None;
            }
            stream.read(&mut fields)?;
            let index = u16_at(&fields, 2)?;
            used[usize::from(index)] = true;
            if !read_by_calamine(index) {
                xfs.push((index, data + 2));
            }
        } else if kind == EOF {
            break;
        }
        stream.position = data + length;
    }
    let mut slots = FORMAT_SLOTS.filter(|slot| !used[usize::from(*slot)]);
    let mut remap = HashMap::new();
    for (index, _) in &formats {
        if remap.insert(*index, slots.next()?).is_some() {
            return None;
        }
    }
    let mut edits = Vec::new();
    for (index, at) in formats.into_iter().chain(xfs) {
        let Some(new) = remap.get(&index) else {
            continue;
        };
        let changes = index.to_le_bytes().into_iter().zip(new.to_le_bytes());
        for (offset, (old, new)) in changes.enumerate() {
            if old != new {
                edits.push((stream.file_offset(at + offset as u64)?, new));
            }
        }
    }
    Some(edits)
}

enum Plan {
    Edits(Vec<(u64, u8)>),
    Refuse(String),
    TooLarge(IqlebError),
}

fn plan(file: &Source, length: u64, budget: &Budget) -> Option<Plan> {
    let (compound, header) = open_compound(file, length)?;
    let mut edits = workbook_name::edits(&compound, &header).unwrap_or_default();
    edits.extend(guard::unused_mini_fat_edits(&compound, &header));
    let Some((chain, shift, size)) = workbook_chain(&compound, &header, length) else {
        return Some(Plan::Edits(edits));
    };
    let mut stream = Stream {
        reader: BufReader::with_capacity(1 << 16, file),
        chain: &chain,
        shift,
        size,
        position: 0,
        at: None,
    };
    if let Some((version, codepage, at)) = codepage_record(&mut stream) {
        let replacement = match (version, codepage) {
            (0x0600, 1200) => None,
            (0x0600, _) => Some(1200),
            (0x0200..=0x0500, 32768) => Some(10000),
            (0x0200..=0x0500, 32769) => Some(1252),
            (0x0200..=0x0500, 0..=2) => Some(1252),
            (0x0200..=0x0500, codepage) if DOUBLE_BYTE.contains(&codepage) => {
                return Some(Plan::Refuse(refusal(codepage)))
            }
            (0x0200..=0x0500, codepage) if UNREADABLE.contains(&codepage) => {
                if version != BIFF5 || !ascii_text(&mut stream) {
                    return Some(Plan::Refuse(refusal(codepage)));
                }
                Some(1252)
            }
            _ => None,
        };
        if let Some(replacement) = replacement {
            for (index, byte) in u16::to_le_bytes(replacement).into_iter().enumerate() {
                edits.push((stream.file_offset(at + index as u64)?, byte));
            }
        }
    }
    stream.position = 0;
    match records::edits(&mut stream) {
        Ok(found) => edits.extend(found),
        Err(message) => return Some(Plan::Refuse(message)),
    }
    stream.position = 0;
    match formula::short_records(&mut stream, budget) {
        Ok(found) => edits.extend(found),
        Err(formula::Refusal::Named(message)) => return Some(Plan::Refuse(message)),
        Err(formula::Refusal::Memory(error)) => return Some(Plan::TooLarge(error)),
    }
    stream.position = 0;
    edits.extend(surrogate_edits(&mut stream).unwrap_or_default());
    stream.position = 0;
    edits.extend(format_edits(&mut stream).unwrap_or_default());
    stream.position = 0;
    edits.extend(formula::edits(&mut stream).unwrap_or_default());
    Some(Plan::Edits(edits))
}

fn ascii_text(stream: &mut Stream<'_>) -> bool {
    let mut header = [0; 4];
    stream.position = 0;
    while stream.position + 4 <= stream.size {
        if stream.read(&mut header).is_none() {
            return false;
        }
        let kind = u16::from_le_bytes([header[0], header[1]]);
        let length = u64::from(u16::from_le_bytes([header[2], header[3]]));
        let data = stream.position;
        if let Some(&(_, at, width)) = STRING_FIELDS.iter().find(|field| field.0 == kind) {
            let mut body = vec![0; length.min(MAX_RECORD_BYTES) as usize];
            let text = stream.read(&mut body).and_then(|()| {
                let count = if width == 1 {
                    usize::from(*body.get(at)?)
                } else {
                    usize::from(u16_at(&body, at)?)
                };
                body.get(at + width..at + width + count)
            });
            if !text.is_some_and(<[u8]>::is_ascii) {
                return false;
            }
        }
        stream.position = data + length;
    }
    true
}

fn refusal(codepage: u16) -> String {
    let name = match codepage {
        932 => "Shift-JIS ",
        936 => "GBK ",
        949 => "Korean ",
        950 => "Big5 ",
        _ => "",
    };
    let reason = if DOUBLE_BYTE.contains(&codepage) {
        "a double-byte code page that cannot be read without garbling it"
    } else {
        "a single-byte code page Iqleb cannot decode, and the workbook holds text outside ASCII"
    };
    format!(
        "unsupported-encoding: this Excel 5/95 workbook stores its text in {name}code page {codepage}, {reason}; re-save it as .xlsx or as an Excel 97-2003 .xls"
    )
}

pub(super) fn normalized(
    path: &Path,
    budget: &Budget,
) -> Result<Option<crate::claim::StagedTemp>, IqlebError> {
    let size = guard::check(path, budget.remaining())?;
    budget
        .reserve("the .xls sheets", size)?
        .keep_charged_for_the_whole_conversion();
    let edits = match Source::scan(path, |file, length| plan(file, length, budget))? {
        Some(Plan::TooLarge(error)) => return Err(error),
        Some(Plan::Refuse(message)) => {
            return Err(IqlebError::ReadFailed {
                path: path.display().to_string(),
                detail: Detail::ours(Ours::WorkbookDamaged { message }),
            })
        }
        Some(Plan::Edits(edits)) if !edits.is_empty() => edits,
        _ => return Ok(None),
    };
    Source::scan(path, |file, _| repaired_copy(file, edits))?
        .map(Some)
        .map_err(|error| {
            IqlebError::temp_unusable("the repaired copy of this .xls workbook", error)
        })
}

fn repaired_copy(
    file: &Source,
    edits: Vec<(u64, u8)>,
) -> std::io::Result<crate::claim::StagedTemp> {
    let copy = crate::claim::staged_temp()?;
    let mut output = crate::claim::open_for_write(&copy)?;
    std::io::copy(&mut BufReader::with_capacity(1 << 16, file), &mut output)?;
    for (offset, byte) in edits {
        output.seek(SeekFrom::Start(offset))?;
        output.write_all(&[byte])?;
    }
    Ok(copy)
}

#[cfg(test)]
mod tests;
