use std::collections::HashSet;
use std::io::{self, Read, Seek, SeekFrom};

use super::errors::invalid_header;
use super::page_reader::LZW_TAIL;
use crate::charge::charged_read_exact;

const MAX_ENTRY_BYTES: usize = 20;
const MAX_OFFSET_BYTES: usize = 8;

pub(super) struct Layout {
    pub(super) little_endian: bool,
    pub(super) bigtiff: bool,
    pub(super) first_ifd: u64,
}

impl Layout {
    pub(super) fn read<R: Read + Seek>(inner: &mut R) -> Result<Self, image::ImageError> {
        inner.seek(SeekFrom::Start(0))?;
        let mut header = [0u8; 16];
        inner.read_exact(&mut header[..8])?;
        let little_endian = match &header[..2] {
            b"II" => true,
            b"MM" => false,
            _ => return Err(invalid_header("TIFF byte-order marker is invalid")),
        };
        match read_u16([header[2], header[3]], little_endian) {
            42 => Ok(Self {
                little_endian,
                bigtiff: false,
                first_ifd: read_offset(&header[4..8], little_endian),
            }),
            43 => {
                inner.read_exact(&mut header[8..16])?;
                if read_u16([header[4], header[5]], little_endian) != 8
                    || read_u16([header[6], header[7]], little_endian) != 0
                {
                    return Err(invalid_header("BigTIFF header layout is invalid"));
                }
                Ok(Self {
                    little_endian,
                    bigtiff: true,
                    first_ifd: read_offset(&header[8..16], little_endian),
                })
            }
            _ => Err(invalid_header("TIFF version marker is invalid")),
        }
    }

    pub(super) fn duplicate_tag<R: Read + Seek>(
        &self,
        inner: &mut R,
        ifd_offset: u64,
    ) -> io::Result<Option<u16>> {
        let (count_bytes, entry_bytes) = if self.bigtiff { (8, 20) } else { (2, 12) };
        let mut field = [0u8; 8];
        inner.seek(SeekFrom::Start(ifd_offset))?;
        inner.read_exact(&mut field[..count_bytes])?;
        let mut entry = vec![0u8; entry_bytes.min(MAX_ENTRY_BYTES)];
        let mut seen = HashSet::new();
        for _ in 0..read_offset(&field[..count_bytes], self.little_endian) {
            inner.read_exact(&mut entry)?;
            let tag = read_u16([entry[0], entry[1]], self.little_endian);
            if !seen.insert(tag) {
                return Ok(Some(tag));
            }
        }
        Ok(None)
    }

    pub(super) fn next_ifd<R: Read + Seek>(
        &self,
        inner: &mut R,
        ifd_offset: u64,
    ) -> io::Result<u64> {
        let width = if self.bigtiff { 8 } else { 4 };
        let mut field = [0u8; 8];
        let at = next_pointer_at(inner, ifd_offset, self.little_endian, self.bigtiff)?;
        inner.seek(SeekFrom::Start(at))?;
        inner.read_exact(&mut field[..width])?;
        Ok(read_offset(&field[..width], self.little_endian))
    }
}

pub(super) fn next_pointer_at<R: Read + Seek>(
    inner: &mut R,
    ifd_offset: u64,
    little_endian: bool,
    bigtiff: bool,
) -> io::Result<u64> {
    let (count_bytes, entry_bytes) = if bigtiff { (8, 20) } else { (2, 12) };
    let mut field = [0u8; 8];
    inner.seek(SeekFrom::Start(ifd_offset))?;
    inner.read_exact(&mut field[..count_bytes])?;
    read_offset(&field[..count_bytes], little_endian)
        .checked_mul(entry_bytes)
        .and_then(|size| {
            size.checked_add(ifd_offset)?
                .checked_add(count_bytes as u64)
        })
        .ok_or_else(|| io::Error::from(io::ErrorKind::InvalidData))
}

pub(super) fn read_offset(bytes: &[u8], little_endian: bool) -> u64 {
    let mut field = [0u8; 8];
    field[8 - bytes.len()..].copy_from_slice(bytes);
    if little_endian {
        field[8 - bytes.len()..].reverse();
    }
    u64::from_be_bytes(field)
}

pub(super) struct Entry {
    pub(super) kind: u16,
    pub(super) count: u64,
    pub(super) value_at: u64,
}

pub(super) fn find_entry<R: Read + Seek>(
    inner: &mut R,
    ifd_offset: u64,
    little_endian: bool,
    bigtiff: bool,
    tag: u16,
) -> io::Result<Option<Entry>> {
    let (count_bytes, entry_bytes, value_at) = if bigtiff { (8, 20, 12) } else { (2, 12, 8) };
    let mut field = [0u8; 8];
    inner.seek(SeekFrom::Start(ifd_offset))?;
    inner.read_exact(&mut field[8 - count_bytes..])?;
    if little_endian {
        field[8 - count_bytes..].reverse();
    }
    let mut found = None;
    for entry in (0..u64::from_be_bytes(field))
        .map(|index| ifd_offset + count_bytes as u64 + index * entry_bytes)
    {
        inner.seek(SeekFrom::Start(entry))?;
        let mut head = [0u8; 12];
        inner.read_exact(&mut head[..value_at as usize])?;
        if read_u16([head[0], head[1]], little_endian) == tag {
            found = Some(Entry {
                kind: read_u16([head[2], head[3]], little_endian),
                count: read_offset(&head[4..value_at as usize], little_endian),
                value_at: entry + value_at,
            });
        }
    }
    Ok(found)
}

pub(super) fn photometric_value<R: Read + Seek>(
    inner: &mut R,
    ifd_offset: u64,
    little_endian: bool,
    bigtiff: bool,
) -> io::Result<Option<u64>> {
    Ok(find_entry(inner, ifd_offset, little_endian, bigtiff, 262)?
        .filter(|entry| entry.kind == 3)
        .map(|entry| entry.value_at))
}

pub(super) fn trimmed_in_memory(bytes: &[u8]) -> Option<Vec<u8>> {
    let mut inner = io::Cursor::new(bytes);
    let layout = Layout::read(&mut inner).ok()?;
    let (at, patch) = trimmed_bits_per_sample(
        &mut inner,
        layout.first_ifd,
        layout.little_endian,
        layout.bigtiff,
    )
    .ok()??;
    let at = usize::try_from(at).ok()?;
    let mut patched = bytes.to_vec();
    patched
        .get_mut(at..at.checked_add(patch.len())?)?
        .copy_from_slice(&patch);
    Some(patched)
}

pub(super) fn trimmed_bits_per_sample<R: Read + Seek>(
    inner: &mut R,
    ifd_offset: u64,
    little_endian: bool,
    bigtiff: bool,
) -> io::Result<Option<(u64, Vec<u8>)>> {
    let field = if bigtiff { 8 } else { 4 };
    let Some(bits) =
        find_entry(inner, ifd_offset, little_endian, bigtiff, 258)?.filter(|entry| entry.kind == 3)
    else {
        return Ok(None);
    };
    let samples = match find_entry(inner, ifd_offset, little_endian, bigtiff, 277)? {
        Some(entry) if entry.kind == 3 => {
            let mut value = [0u8; 2];
            inner.seek(SeekFrom::Start(entry.value_at))?;
            inner.read_exact(&mut value)?;
            u64::from(read_u16(value, little_endian))
        }
        _ => return Ok(None),
    };
    if bits.count <= samples {
        return Ok(None);
    }
    let mut value = vec![0u8; field.min(MAX_OFFSET_BYTES)];
    inner.seek(SeekFrom::Start(bits.value_at))?;
    inner.read_exact(&mut value)?;
    if bits.count * 2 > field as u64 && samples * 2 <= field as u64 {
        inner.seek(SeekFrom::Start(read_offset(&value, little_endian)))?;
        value.fill(0);
        inner.read_exact(&mut value[..samples as usize * 2])?;
    }
    let mut patch = ordered(&samples.to_be_bytes()[8 - field..], little_endian);
    patch.extend(value);
    Ok(Some((bits.value_at - field as u64, patch)))
}

pub(super) fn lzw_byte_counts<R: Read + Seek>(
    inner: &mut R,
    ifd_offset: u64,
    little_endian: bool,
    bigtiff: bool,
) -> io::Result<Option<(u64, Vec<u8>)>> {
    let mut entry = |tag| find_entry(inner, ifd_offset, little_endian, bigtiff, tag);
    let compression = entry(259)?;
    let counts = match entry(325)? {
        Some(tiles) => Some(tiles),
        None => entry(279)?,
    };
    let (Some(compression), Some(counts)) = (compression, counts) else {
        return Ok(None);
    };
    inner.seek(SeekFrom::Start(compression.value_at))?;
    let mut value = [0u8; 2];
    inner.read_exact(&mut value)?;
    let size = match counts.kind {
        3 => 2,
        4 => 4,
        16 => 8,
        _ => return Ok(None),
    };
    let Some(total) = counts.count.checked_mul(size) else {
        return Ok(None);
    };
    if compression.kind != 3 || read_u16(value, little_endian) != 5 {
        return Ok(None);
    }
    let field = if bigtiff { 8 } else { 4 };
    let at = if total <= field {
        counts.value_at
    } else {
        inner.seek(SeekFrom::Start(counts.value_at))?;
        let mut pointer = [0u8; 8];
        inner.read_exact(&mut pointer[..field as usize])?;
        read_offset(&pointer[..field as usize], little_endian)
    };
    inner.seek(SeekFrom::Start(at))?;
    if total > inner.seek(SeekFrom::End(0))?.saturating_sub(at) {
        return Ok(None);
    }
    inner.seek(SeekFrom::Start(at))?;
    let mut bytes = charged_read_exact(&mut *inner, "TIFF strip byte counts", total)?;
    let limit = u64::MAX >> (64 - 8 * size);
    for chunk in bytes.chunks_exact_mut(size as usize) {
        let padded = read_offset(chunk, little_endian)
            .saturating_add(LZW_TAIL)
            .min(limit);
        chunk.copy_from_slice(&ordered(
            &padded.to_be_bytes()[8 - size as usize..],
            little_endian,
        ));
    }
    Ok(Some((at, bytes)))
}

pub(super) fn missing_strip_counts<R: Read + Seek>(
    inner: &mut R,
    ifd_offset: u64,
    little_endian: bool,
    bigtiff: bool,
    length: u64,
    as_grey: bool,
) -> io::Result<Option<Vec<u8>>> {
    let (count_bytes, entry_bytes, field) = if bigtiff { (8, 20, 8) } else { (2, 12, 4) };
    let mut head = [0u8; 8];
    inner.seek(SeekFrom::Start(ifd_offset))?;
    inner.read_exact(&mut head[..count_bytes])?;
    let entries = read_offset(&head[..count_bytes], little_endian);
    let table_bytes = entries.saturating_mul(entry_bytes as u64);
    if table_bytes > length.saturating_sub(ifd_offset) {
        return Ok(None);
    }
    let table = charged_read_exact(&mut *inner, "TIFF directory table", table_bytes)?;
    let tag_of = |entry: &[u8]| read_u16([entry[0], entry[1]], little_endian);
    let find = |tag: u16| {
        table
            .chunks_exact(entry_bytes)
            .find(|entry| tag_of(entry) == tag)
    };
    let scalar = |tag: u16| {
        let entry = find(tag)?;
        let value = &entry[4 + field..];
        match read_u16([entry[2], entry[3]], little_endian) {
            3 => Some(u64::from(read_u16([value[0], value[1]], little_endian))),
            4 => Some(read_offset(&value[..4], little_endian)),
            16 if bigtiff => Some(read_offset(value, little_endian)),
            _ => None,
        }
    };
    let (Some(offsets), None, None, None) = (find(273), find(279), find(324), find(325)) else {
        return Ok(None);
    };
    if scalar(259).unwrap_or(1) != 1 || scalar(284).unwrap_or(1) != 1 {
        return Ok(None);
    }
    let width = scalar(256).filter(|&width| width > 0);
    let height = scalar(257).filter(|&height| height > 0);
    let samples = scalar(277).unwrap_or(1);
    let (Some(width), Some(height)) = (width, height) else {
        return Ok(None);
    };
    let bits_per_pixel = match find(258) {
        None => samples,
        Some(entry) if read_u16([entry[2], entry[3]], little_endian) == 3 => {
            let count = read_offset(&entry[4..4 + field], little_endian);
            if count == 0 || count > 64 || (count != 1 && count != samples) {
                return Ok(None);
            }
            let bytes = read_values(inner, entry, field, 2, count, length, little_endian)?;
            let sum: u64 = bytes
                .as_chunks::<2>()
                .0
                .iter()
                .map(|bits| u64::from(read_u16([bits[0], bits[1]], little_endian)))
                .sum();
            if count == 1 {
                sum * samples
            } else {
                sum
            }
        }
        Some(_) => return Ok(None),
    };
    let rows_per_strip = scalar(278).unwrap_or(height).clamp(1, height);
    let strips = height.div_ceil(rows_per_strip);
    let offset_size: u64 = match read_u16([offsets[2], offsets[3]], little_endian) {
        3 => 2,
        4 => 4,
        16 if bigtiff => 8,
        _ => return Ok(None),
    };
    if read_offset(&offsets[4..4 + field], little_endian) != strips
        || strips.saturating_mul(offset_size) > length
    {
        return Ok(None);
    }
    let row_bytes = (u128::from(width) * u128::from(bits_per_pixel)).div_ceil(8);
    let counts: Vec<u8> = (0..strips)
        .flat_map(|index| {
            let rows = rows_per_strip.min(height - index * rows_per_strip);
            let count =
                u32::try_from(row_bytes.saturating_mul(u128::from(rows))).unwrap_or(u32::MAX);
            ordered(&count.to_be_bytes(), little_endian)
        })
        .collect();

    let ifd_bytes = (count_bytes + (entries as usize + 1) * entry_bytes + field) as u64;
    let mut counts_entry = Vec::with_capacity(entry_bytes.min(MAX_ENTRY_BYTES));
    counts_entry.extend(ordered(&279u16.to_be_bytes(), little_endian));
    counts_entry.extend(ordered(&4u16.to_be_bytes(), little_endian));
    counts_entry.extend(ordered(&strips.to_be_bytes()[8 - field..], little_endian));
    let spilled = counts.len() > field;
    if spilled {
        counts_entry.extend(ordered(
            &(length + 1 + ifd_bytes).to_be_bytes()[8 - field..],
            little_endian,
        ));
    } else {
        counts_entry.extend(&counts);
        counts_entry.resize(entry_bytes.min(MAX_ENTRY_BYTES), 0);
    }
    let mut overlay = ordered(
        &(entries + 1).to_be_bytes()[8 - count_bytes..],
        little_endian,
    );
    let mut placed = false;
    for entry in table.chunks_exact(entry_bytes) {
        if !placed && tag_of(entry) > 279 {
            overlay.extend(&counts_entry);
            placed = true;
        }
        let at = overlay.len();
        overlay.extend(entry);
        if as_grey && tag_of(entry) == 262 && read_u16([entry[2], entry[3]], little_endian) == 3 {
            overlay[at + 4 + field..at + 6 + field]
                .copy_from_slice(&ordered(&1u16.to_be_bytes(), little_endian));
        }
    }
    if !placed {
        overlay.extend(&counts_entry);
    }
    overlay.resize(overlay.len() + field, 0);
    if spilled {
        overlay.extend(&counts);
    }
    Ok(Some(overlay))
}

pub(super) fn read_values<R: Read + Seek>(
    inner: &mut R,
    entry: &[u8],
    field: usize,
    size: usize,
    count: u64,
    length: u64,
    little_endian: bool,
) -> io::Result<Vec<u8>> {
    let total = count
        .checked_mul(size as u64)
        .filter(|&total| total <= length)
        .ok_or_else(|| io::Error::from(io::ErrorKind::InvalidData))?;
    let value = &entry[4 + field..];
    if total <= field as u64 {
        return Ok(value[..total as usize].to_vec());
    }
    inner.seek(SeekFrom::Start(read_offset(&value[..field], little_endian)))?;
    charged_read_exact(&mut *inner, "TIFF tag values", total)
}

pub(super) fn ordered(big_endian: &[u8], little_endian: bool) -> Vec<u8> {
    let mut bytes = big_endian.to_vec();
    if little_endian {
        bytes.reverse();
    }
    bytes
}

pub(super) fn read_u16(bytes: [u8; 2], little_endian: bool) -> u16 {
    if little_endian {
        u16::from_le_bytes(bytes)
    } else {
        u16::from_be_bytes(bytes)
    }
}
