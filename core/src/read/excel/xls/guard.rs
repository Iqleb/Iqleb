use std::collections::hash_map::Entry;
use std::collections::HashMap;

use super::{
    directory_entries, is_formula, nested, open_compound, split_entries, u16_at, u32_at,
    workbook_chain, workbook_entry, BufReader, Compound, Path, Read, Source, Stream, BIFF8,
    CONTINUE, EOF, FIRST_SPECIAL_SECTOR, MINI_STREAM_CUTOFF, WORKBOOK_NAMES,
};
use crate::read::dimensions::{
    group_digits, human_bytes, latin1_utf8_len, reject_if_oversized, reject_if_xls_oversized,
    utf16_utf8_len, Extent, XlsLoad, XlsTable,
};
use crate::read::excel::OLE_MAGIC;
use crate::{Detail, IqlebError, Ours, SheetMeasure};

const BOUND_SHEET: u16 = 0x0085;
const SUBSTREAM_BOF: u16 = 0x0809;
const DIMENSIONS: u16 = 0x0200;
const MUL_RK: u16 = 0x00BD;
const LABEL_SST: u16 = 0x00FD;
const LABEL: u16 = 0x0204;
const RSTRING: u16 = 0x00D6;
const STRING: u16 = 0x0207;
const CELL_RECORDS: [u16; 6] = [0x0203, 0x0204, 0x00D6, 0x0205, 0x027E, 0x00FD];
const FORMULA_FIXED_BYTES: u64 = 22;
const SCAN_ALLOWANCE: u64 = 64 * 1024;
const NAME_BODY: usize = 8 + 2 * 255;

#[derive(Default)]
struct Scan {
    declared: u64,
    extent: Extent,
    formulas: u64,
    strings: u64,
    text: u64,
    bytes: u64,
    past_table: Option<u32>,
}

impl Scan {
    fn load(&self) -> XlsLoad {
        XlsLoad {
            cells: self.extent.cells(),
            formulas: self.formulas,
            strings: self.strings,
            text: self.text,
        }
    }
}

fn text_bytes(stream: &mut Stream<'_>, header: &[u8], at: usize, available: usize) -> Option<u64> {
    let wide = header[at + 2] & 1 == 1;
    let width = 1 + usize::from(wide);
    let mut remaining = (usize::from(u16_at(header, at)?) * width).min(available);
    let mut chunk = [0u8; 256];
    let mut bytes = 0u64;
    while remaining > 0 {
        let taken = remaining.min(chunk.len());
        stream.read(&mut chunk[..taken])?;
        bytes += if wide {
            utf16_utf8_len(&chunk[..taken])
        } else {
            latin1_utf8_len(&chunk[..taken])
        };
        remaining -= taken;
    }
    Some(bytes)
}

const MAX_XLS_CELLS: u64 = 65_536 * 256;
const END_OF_CHAIN: u32 = 0xFFFF_FFFE;

fn damaged_dimensions(path: &Path, sheet: &str, declared: u64) -> IqlebError {
    IqlebError::InvalidData {
        path: path.display().to_string(),
        expected: Detail::name("XLS"),
        detail: Detail::ours(Ours::ExcelSheetDimensionsDamaged {
            sheet: sheet.to_string(),
            cells: group_digits(declared),
            limit: group_digits(MAX_XLS_CELLS),
        }),
    }
}

fn invalid(path: &Path, detail: String) -> IqlebError {
    IqlebError::InvalidData {
        path: path.display().to_string(),
        expected: Detail::name("XLS"),
        detail: Detail::ours(Ours::WorkbookDamaged { message: detail }),
    }
}

pub(super) fn check(path: &Path, memory_budget: u64) -> Result<u64, IqlebError> {
    Source::scan(path, |file, length| {
        measured(path, file, length, memory_budget)
    })?
}

fn measured(
    path: &Path,
    file: &Source,
    length: u64,
    memory_budget: u64,
) -> Result<u64, IqlebError> {
    let Some((compound, header)) =
        container(file, length, memory_budget).map_err(|detail| invalid(path, detail))?
    else {
        return Ok(0);
    };
    let Some((chain, shift, size)) =
        chains(&compound, &header, length).map_err(|detail| invalid(path, detail))?
    else {
        return Ok(0);
    };
    let mut stream = Stream {
        reader: BufReader::with_capacity(1 << 16, file),
        chain: &chain,
        shift,
        size,
        position: 0,
        at: None,
    };
    sheet_name_lengths(&mut stream).map_err(|detail| invalid(path, detail))?;
    let strings = strings::lengths(&mut stream).map_err(|detail| invalid(path, detail))?;
    sheets(path, &mut stream, &strings, memory_budget)
}

fn container(
    file: &Source,
    length: u64,
    memory_budget: u64,
) -> Result<Option<(Compound<'_>, Vec<u8>)>, String> {
    let mut header = Vec::with_capacity(512);
    if file.take(512).read_to_end(&mut header).is_err() || !header.starts_with(&OLE_MAGIC) {
        return Ok(None);
    }
    if header.len() < 512 {
        return Err("its header is cut short".to_string());
    }
    let Some(shift) = u16_at(&header, 30).filter(|shift| matches!(shift, 9 | 12)) else {
        return Err("its sector size is neither 512 nor 4096 bytes".to_string());
    };
    if u16_at(&header, 32) != Some(6) {
        return Err("its mini sector size is not 64 bytes".to_string());
    }
    let word = |at| u64::from(u32_at(&header, at).unwrap_or(0));
    let sectors = length >> shift;
    for (what, at) in [("FAT", 44), ("mini FAT", 64), ("DIFAT", 72)] {
        if word(at) > sectors {
            return Err(format!(
                "its header declares {} {what} sectors, but the file holds only {sectors} sectors",
                word(at)
            ));
        }
    }
    let reserved = (word(44) + word(64)) << shift;
    if reserved > memory_budget {
        return Err(format!(
            "its header makes the reader reserve {} — above the {} safety limit",
            human_bytes(reserved),
            human_bytes(memory_budget)
        ));
    }
    let probe = Compound {
        file,
        shift: u32::from(shift),
        sectors,
        fat: Vec::new(),
    };
    difat_is_sound(&probe, &header)?;
    open_compound(file, length)
        .map(Some)
        .ok_or_else(|| "its FAT sectors cannot be read".to_string())
}

fn difat_is_sound(compound: &Compound<'_>, header: &[u8]) -> Result<(), String> {
    let entries = (1usize << compound.shift) / 4 - 1;
    let mut listed = (0..109)
        .filter_map(|i| u32_at(header, 76 + i * 4))
        .filter(|id| *id < FIRST_SPECIAL_SECTOR)
        .count() as u64;
    let mut next = u32_at(header, 68).unwrap_or(FIRST_SPECIAL_SECTOR);
    let mut hops = 0;
    while next < FIRST_SPECIAL_SECTOR {
        hops += 1;
        if hops > compound.sectors {
            return Err("its DIFAT chain loops".to_string());
        }
        let sector = compound
            .read_sector(next)
            .ok_or_else(|| "its DIFAT chain runs past the end of the file".to_string())?;
        listed += (0..entries)
            .filter_map(|i| u32_at(&sector, i * 4))
            .filter(|id| *id < FIRST_SPECIAL_SECTOR)
            .count() as u64;
        next = u32_at(&sector, entries * 4).unwrap_or(FIRST_SPECIAL_SECTOR);
    }
    if listed > compound.sectors {
        return Err("its DIFAT lists more FAT sectors than the file holds".to_string());
    }
    Ok(())
}

fn loops(table: &[u32], start: u32, limit: u64) -> bool {
    let (mut id, mut hops) = (start, 0u64);
    while id < FIRST_SPECIAL_SECTOR && (id as usize) < table.len() {
        hops += 1;
        if hops > limit {
            return true;
        }
        id = table[id as usize];
    }
    false
}

pub(super) fn unused_mini_fat_edits(compound: &Compound<'_>, header: &[u8]) -> Vec<(u64, u8)> {
    let Some(directory) = directory_entries(compound, header) else {
        return Vec::new();
    };
    let entries = split_entries(&directory);
    if mini_stream_needed(header, &entries) {
        return Vec::new();
    }
    let empty = END_OF_CHAIN.to_le_bytes().into_iter().chain([0; 4]);
    (60..)
        .zip(empty)
        .filter(|(at, byte)| header.get(*at) != Some(byte))
        .map(|(at, byte)| (at as u64, byte))
        .collect()
}

fn mini_stream_needed(header: &[u8], entries: &[&[u8]]) -> bool {
    let word = |bytes: &[u8], at| u32_at(bytes, at).unwrap_or(0);
    word(header, 64) > 0
        && entries.iter().enumerate().any(|(index, entry)| {
            let size = u64::from(word(entry, 120));
            if index == 0 {
                size > 0
            } else {
                entry.get(66) == Some(&2) && (1..MINI_STREAM_CUTOFF).contains(&size)
            }
        })
}

type WorkbookChain = (Vec<u64>, u32, u64);

fn chains(
    compound: &Compound<'_>,
    header: &[u8],
    length: u64,
) -> Result<Option<WorkbookChain>, String> {
    let word = |bytes: &[u8], at| u32_at(bytes, at).unwrap_or(0);
    let ends_inside = |at: u64, shift: u32, index: u64, size: u64| {
        at + (1u64 << shift).min(size.saturating_sub(index << shift)) <= length
    };
    if loops(&compound.fat, word(header, 48), compound.sectors) {
        return Err("its directory chain loops".to_string());
    }
    let directory = directory_entries(compound, header)
        .ok_or_else(|| "its directory chain cannot be followed".to_string())?;
    let entries = split_entries(&directory);
    if compound.shift == 12 {
        let oversized = entries.iter().find_map(|entry| {
            let upper = u64::from(word(entry, 124));
            (upper != 0).then(|| upper << 32 | u64::from(word(entry, 120)))
        });
        if let Some(size) = oversized {
            return Err(format!(
                "its directory declares a stream of {size} bytes, more than an .xls stream can hold"
            ));
        }
    }
    let Some(root) = entries.first() else {
        return Err("its directory is empty".to_string());
    };
    let mini_stream = mini_stream_needed(header, &entries).then_some(root);
    let sized = [
        mini_stream.map(|root| ("mini stream", *root)),
        workbook_entry(&entries).map(|stream| ("workbook stream", stream)),
    ];
    for (what, entry) in sized.into_iter().flatten() {
        let size = u64::from(word(entry, 120));
        if size > length {
            return Err(format!(
                "its {what} is {size} bytes, larger than the {length}-byte file"
            ));
        }
    }
    if let Some(root) = mini_stream {
        let wanted = u64::from(word(root, 120)).div_ceil(1 << compound.shift);
        for (start, count, size) in [
            (word(root, 116), wanted, u64::from(word(root, 120))),
            (word(header, 60), u64::from(word(header, 64)), u64::MAX),
        ] {
            let followed = compound
                .chain(start, count)
                .filter(|ids| {
                    ids.iter().enumerate().all(|(index, id)| {
                        let at = compound.sector_offset(*id);
                        ends_inside(at, compound.shift, index as u64, size)
                    })
                })
                .is_some();
            if !followed {
                return Err("its mini stream chain cannot be followed".to_string());
            }
        }
    }
    if workbook_entry(&entries).is_none() {
        if names_a_workbook_with_a_wrong_length(&entries) {
            return Err(
                "its directory entry for the workbook stream declares a name length that does not match its name"
                    .to_string(),
            );
        }
        return Ok(None);
    }
    let chain = workbook_chain(compound, header, length)
        .filter(|(offsets, shift, size)| {
            offsets.len() as u64 == size.div_ceil(1 << shift)
                && offsets
                    .iter()
                    .enumerate()
                    .all(|(index, at)| ends_inside(*at, *shift, index as u64, *size))
        })
        .ok_or_else(|| "its workbook stream chain cannot be followed".to_string())?;
    if shares_a_sector(compound, header, &entries, &chain) {
        return Err(
            "its workbook stream shares a sector with the FAT, the directory or another stream"
                .to_string(),
        );
    }
    Ok(Some(chain))
}

fn names_a_workbook_with_a_wrong_length(entries: &[&[u8]]) -> bool {
    let nested = nested(entries);
    entries.iter().enumerate().any(|(index, entry)| {
        let units: Vec<u16> = (0..32)
            .filter_map(|unit| u16_at(entry, unit * 2))
            .take_while(|&unit| unit != 0)
            .collect();
        entry[66] == 2
            && !nested[index]
            && String::from_utf16(&units).is_ok_and(|name| {
                WORKBOOK_NAMES
                    .iter()
                    .any(|wanted| name.eq_ignore_ascii_case(wanted))
            })
    })
}

fn fat_sector_ids(compound: &Compound<'_>, header: &[u8]) -> Vec<u32> {
    let entries = (1usize << compound.shift) / 4 - 1;
    let mut ids: Vec<u32> = (0..109)
        .filter_map(|i| u32_at(header, 76 + i * 4))
        .filter(|id| *id < FIRST_SPECIAL_SECTOR)
        .collect();
    let mut next = u32_at(header, 68).unwrap_or(FIRST_SPECIAL_SECTOR);
    let mut hops = 0;
    while next < FIRST_SPECIAL_SECTOR && hops <= compound.sectors {
        hops += 1;
        ids.push(next);
        let Some(sector) = compound.read_sector(next) else {
            break;
        };
        ids.extend(
            (0..entries)
                .filter_map(|i| u32_at(&sector, i * 4))
                .filter(|id| *id < FIRST_SPECIAL_SECTOR),
        );
        next = u32_at(&sector, entries * 4).unwrap_or(FIRST_SPECIAL_SECTOR);
    }
    ids
}

fn shares_a_sector(
    compound: &Compound<'_>,
    header: &[u8],
    entries: &[&[u8]],
    workbook: &WorkbookChain,
) -> bool {
    let (offsets, shift, size) = workbook;
    if *shift != compound.shift || *size < MINI_STREAM_CUTOFF {
        return false;
    }
    let word = |bytes: &[u8], at| u32_at(bytes, at).unwrap_or(0);
    let count = compound.sectors as usize;
    let mut owned = vec![false; count];
    for at in offsets {
        if let Some(slot) = owned.get_mut((at >> shift).saturating_sub(1) as usize) {
            *slot = true;
        }
    }
    let claimed = |id: u32| owned.get(id as usize).copied().unwrap_or(false);
    if fat_sector_ids(compound, header).into_iter().any(claimed) {
        return true;
    }
    let workbook_stream = workbook_entry(entries);
    let mut visited = vec![false; count];
    let mut starts = vec![word(header, 48)];
    if let Some(root) = entries
        .first()
        .filter(|_| mini_stream_needed(header, entries))
    {
        starts.extend([word(header, 60), word(root, 116)]);
    }
    for entry in entries {
        let is_other_stream = entry.get(66) == Some(&2)
            && u64::from(word(entry, 120)) >= MINI_STREAM_CUTOFF
            && !workbook_stream.is_some_and(|stream| std::ptr::eq(stream, *entry));
        if is_other_stream {
            starts.push(word(entry, 116));
        }
    }
    for start in starts {
        let mut id = start;
        while let Some(seen) = visited.get_mut(id as usize) {
            if *seen {
                break;
            }
            *seen = true;
            if claimed(id) {
                return true;
            }
            id = compound
                .fat
                .get(id as usize)
                .copied()
                .unwrap_or(FIRST_SPECIAL_SECTOR);
        }
    }
    false
}

pub(super) fn walk(
    stream: &mut Stream<'_>,
    start: u64,
    visit: impl FnMut(&mut Stream<'_>, u16, usize) -> Option<()>,
) -> u64 {
    walk_records(stream, start, false, visit)
}

fn walk_records(
    stream: &mut Stream<'_>,
    start: u64,
    nested: bool,
    mut visit: impl FnMut(&mut Stream<'_>, u16, usize) -> Option<()>,
) -> u64 {
    stream.position = start;
    let mut header = [0u8; 4];
    let (mut seen_bof, mut depth, mut ended) = (false, 0usize, false);
    while stream.position + 4 <= stream.size {
        if stream.read(&mut header).is_none() {
            break;
        }
        let kind = u16::from_le_bytes([header[0], header[1]]);
        let length = u64::from(u16::from_le_bytes([header[2], header[3]]));
        let data = stream.position;
        if data + length > stream.size || (ended && kind != CONTINUE) {
            break;
        }
        let mut skip = false;
        if nested {
            if depth > 0 {
                skip = true;
                match kind {
                    SUBSTREAM_BOF => depth += 1,
                    EOF => depth -= 1,
                    _ => (),
                }
            } else if kind == SUBSTREAM_BOF {
                skip = seen_bof;
                depth = usize::from(seen_bof);
                seen_bof = true;
            }
        }
        if !skip && !ended {
            if kind == EOF {
                ended = true;
            } else if visit(stream, kind, length as usize).is_none() {
                break;
            }
        }
        stream.position = data + length;
    }
    stream.position.saturating_sub(start)
}

fn sheet_name(body: &[u8]) -> String {
    let count = usize::from(body[6]);
    let text = &body[8..];
    if body[7] & 1 == 1 {
        let units: Vec<u16> = text
            .as_chunks::<2>()
            .0
            .iter()
            .take(count)
            .filter_map(|pair| u16_at(pair, 0))
            .collect();
        String::from_utf16_lossy(&units)
    } else {
        text.iter()
            .take(count)
            .map(|byte| char::from(*byte))
            .collect()
    }
}

pub(super) fn bound_sheets(stream: &mut Stream<'_>) -> Vec<(String, u64)> {
    bound_records(stream)
        .into_iter()
        .map(|(name, start, _)| (name, start))
        .collect()
}

pub(super) fn bound_records(stream: &mut Stream<'_>) -> Vec<(String, u64, bool)> {
    let mut sheets = Vec::new();
    walk(stream, 0, |stream, kind, length| {
        if kind == BOUND_SHEET && length >= 6 {
            let mut body = vec![0; length.min(NAME_BODY)];
            stream.read(&mut body)?;
            let stored = body.len();
            body.resize(NAME_BODY, 0);
            let width = 1 + usize::from(body[7] & 1);
            let whole = stored >= 8 + usize::from(body[6]) * width;
            sheets.push((sheet_name(&body), u64::from(u32_at(&body, 0)?), whole));
        }
        Some(())
    });
    sheets
}

fn sheet_name_lengths(stream: &mut Stream<'_>) -> Result<(), String> {
    let (mut first, mut biff8) = (true, false);
    let mut found = Ok(());
    walk(stream, 0, |stream, kind, length| {
        let start = stream.position - 4;
        let mut body = [0u8; 8];
        if first {
            first = false;
            if kind == SUBSTREAM_BOF && length >= 2 {
                stream.read(&mut body[..2])?;
                biff8 = u16_at(&body, 0) == Some(BIFF8);
            }
        } else if kind == BOUND_SHEET && biff8 && length >= body.len() {
            stream.read(&mut body)?;
            let expected = body.len() + usize::from(body[6]) * (1 + usize::from(body[7] & 1));
            if length != expected {
                found = Err(format!(
                    "the BOUNDSHEET record at offset {start} of the workbook stream is {length} bytes long, but its sheet name of {} characters needs {expected}; re-save the workbook in a spreadsheet application",
                    body[6]
                ));
                return None;
            }
        }
        Some(())
    });
    found
}

fn declared_cells(body: &[u8]) -> u64 {
    let (first_row, last_row, first_column, last_column) = if body.len() == 10 {
        let at = |i| u32::from(u16_at(body, i).unwrap_or(0));
        (at(0), at(2), at(4), at(6))
    } else {
        let wide = |i| u32_at(body, i).unwrap_or(0);
        let narrow = |i| u32::from(u16_at(body, i).unwrap_or(0));
        (wide(0), wide(4), narrow(8), narrow(10))
    };
    let first_column = if first_column > 0xFF || last_column < first_column {
        0
    } else {
        first_column
    };
    let (last_row, last_column) = if last_row >= 1 && last_column >= 1 {
        (last_row - 1, last_column - 1)
    } else {
        (first_row, first_column)
    };
    let rows = u64::from(last_row.wrapping_sub(first_row).wrapping_add(1));
    let columns = u64::from(last_column.wrapping_sub(first_column).wrapping_add(1));
    rows.saturating_mul(columns)
}

fn scan_sheet(stream: &mut Stream<'_>, start: u64, strings: &[u64]) -> Scan {
    let mut scan = Scan::default();
    let mut fields = [0u8; 14];
    let bytes = walk_records(stream, start, true, |stream, kind, length| {
        if kind == DIMENSIONS && (length == 10 || length == 14) {
            stream.read(&mut fields[..length])?;
            scan.declared = scan.declared.max(declared_cells(&fields[..length]));
        } else if kind == MUL_RK && length >= 6 {
            stream.read(&mut fields[..4])?;
            let (row, first) = (u16_at(&fields, 0)?, u16_at(&fields, 2)?);
            stream.position += length as u64 - 6;
            stream.read(&mut fields[..2])?;
            let last = u16_at(&fields, 0)?;
            scan.extent.include(row.into(), first.into());
            scan.extent.include(row.into(), last.into());
        } else if kind == LABEL_SST && length >= 10 {
            stream.read(&mut fields[..10])?;
            scan.extent
                .include(u16_at(&fields, 0)?.into(), u16_at(&fields, 2)?.into());
            scan.strings += 1;
            if scan.past_table.is_none() {
                scan.past_table = strings::past_table(&fields, strings);
            }
            scan.text = scan
                .text
                .saturating_add(strings::label_bytes(&fields, strings));
        } else if (kind == LABEL || kind == RSTRING) && length >= 9 {
            stream.read(&mut fields[..9])?;
            scan.extent
                .include(u16_at(&fields, 0)?.into(), u16_at(&fields, 2)?.into());
            scan.strings += 1;
            scan.text = scan
                .text
                .saturating_add(text_bytes(stream, &fields, 6, length - 9)?);
        } else if kind == STRING && length >= 3 {
            stream.read(&mut fields[..3])?;
            scan.strings += 1;
            scan.text = scan
                .text
                .saturating_add(text_bytes(stream, &fields, 0, length - 3)?);
        } else if (CELL_RECORDS.contains(&kind) || is_formula(kind)) && length >= 4 {
            stream.read(&mut fields[..4])?;
            scan.extent
                .include(u16_at(&fields, 0)?.into(), u16_at(&fields, 2)?.into());
            if is_formula(kind) {
                scan.formulas += 1;
                scan.text = scan
                    .text
                    .saturating_add((length as u64).saturating_sub(FORMULA_FIXED_BYTES));
            }
        }
        Some(())
    });
    scan.bytes = bytes;
    scan
}

fn sheets(
    path: &Path,
    stream: &mut Stream<'_>,
    strings: &[u64],
    memory_budget: u64,
) -> Result<u64, IqlebError> {
    let allowance = stream.size.saturating_mul(2).saturating_add(SCAN_ALLOWANCE);
    let mut scanned = 0u64;
    let mut listed = 0u64;
    let mut scans: HashMap<u64, Scan> = HashMap::new();
    let mut retained: HashMap<String, XlsLoad> = HashMap::new();
    let mut total = XlsLoad::default();
    let table = XlsTable {
        entries: strings.len() as u64,
        bytes: strings
            .iter()
            .fold(0u64, |sum, bytes| sum.saturating_add(*bytes)),
    };
    for (name, position) in bound_sheets(stream) {
        if position >= stream.size {
            continue;
        }
        let scan = match scans.entry(position) {
            Entry::Occupied(known) => known.into_mut(),
            Entry::Vacant(slot) => {
                let scan = scan_sheet(stream, position, strings);
                scanned = scanned.saturating_add(scan.bytes);
                if scanned > allowance {
                    return Err(overlapping(path));
                }
                slot.insert(scan)
            }
        };
        listed = listed.saturating_add(scan.bytes);
        let load = scan.load();
        if let Some(index) = scan.past_table {
            return Err(invalid(
                path,
                format!(
                    "a LABELSST record of sheet '{name}' refers to shared string {index}, but its shared string table holds {}",
                    strings.len()
                ),
            ));
        }
        if scan.declared > MAX_XLS_CELLS {
            return Err(damaged_dimensions(path, &name, scan.declared));
        }
        reject_if_oversized(
            path,
            &name,
            total.cells.saturating_add(scan.declared),
            SheetMeasure::Declares,
            memory_budget,
        )?;
        reject_if_xls_oversized(path, &name, total.plus(load), table, memory_budget)?;
        let previous = retained.insert(name, load).unwrap_or_default();
        total = total.minus(previous).plus(load);
    }
    if listed > allowance {
        return Err(overlapping(path));
    }
    Ok(total.size(table))
}

fn overlapping(path: &Path) -> IqlebError {
    invalid(
        path,
        "its sheet offsets overlap, so the same records would be read repeatedly".to_string(),
    )
}

mod strings;

#[cfg(test)]
pub(super) mod book_tests;
#[cfg(test)]
mod continuation_tests;
#[cfg(test)]
mod directory_scaling_tests;
#[cfg(test)]
mod header_reserve_tests;
#[cfg(test)]
mod legacy_span_tests;
#[cfg(test)]
mod load_tests;
#[cfg(test)]
mod shared_budget_tests;
#[cfg(test)]
mod sheet_list_tests;
#[cfg(test)]
mod string_tests;
