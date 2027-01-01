use std::io::{self, Read, Seek, SeekFrom};

use tiff::decoder::Decoder;
use tiff::tags::Tag;

use super::chunk_work::{distinct_chunks, note_read};
use super::ifd::{find_entry, ordered, read_offset, read_u16, read_values, Entry, Layout};
use super::lossless_jpeg::{decode, header_of, peek};
use crate::charge::{charged_read_exact, charged_vec};

const REPLACED: [u16; 10] = [258, 259, 266, 273, 279, 317, 324, 325, 347, 530];
const MAX_SAMPLES: u64 = 64;

fn damaged(message: &'static str) -> io::Error {
    crate::own_io(io::ErrorKind::InvalidData, message)
}

fn read_value<R: Read>(inner: &mut R, size: u64, little_endian: bool) -> io::Result<u64> {
    match size {
        2 => {
            let mut bytes = [0u8; 2];
            inner.read_exact(&mut bytes)?;
            Ok(read_offset(&bytes, little_endian))
        }
        4 => {
            let mut bytes = [0u8; 4];
            inner.read_exact(&mut bytes)?;
            Ok(read_offset(&bytes, little_endian))
        }
        _ => {
            let mut bytes = [0u8; 8];
            inner.read_exact(&mut bytes)?;
            Ok(read_offset(&bytes, little_endian))
        }
    }
}

fn first_value<R: Read + Seek>(
    inner: &mut R,
    entry: &Entry,
    field: u64,
    little_endian: bool,
) -> io::Result<Option<u64>> {
    if entry.count == 0 {
        return Ok(None);
    }
    let size = match entry.kind {
        3 => 2,
        4 => 4,
        16 if field == 8 => 8,
        _ => return Ok(None),
    };
    inner.seek(SeekFrom::Start(entry.value_at))?;
    if entry.count.saturating_mul(size) > field {
        let pointer = read_value(inner, field, little_endian)?;
        inner.seek(SeekFrom::Start(pointer))?;
    }
    read_value(inner, size, little_endian).map(Some)
}

pub(super) fn precision_patch<R: Read + Seek>(
    inner: &mut R,
    ifd_offset: u64,
    little_endian: bool,
    bigtiff: bool,
) -> io::Result<Option<(u64, Vec<u8>)>> {
    let mut entry = |tag| find_entry(inner, ifd_offset, little_endian, bigtiff, tag);
    let (Some(compression), Some(bits)) = (entry(259)?, entry(258)?) else {
        return Ok(None);
    };
    let field = if bigtiff { 8u64 } else { 4 };
    if compression.kind != 3
        || bits.kind != 3
        || first_value(inner, &compression, field, little_endian)? != Some(7)
    {
        return Ok(None);
    }
    let mut entry = |tag| find_entry(inner, ifd_offset, little_endian, bigtiff, tag);
    let (offsets, counts) = match entry(324)? {
        Some(tiles) => (Some(tiles), entry(325)?),
        None => (entry(273)?, entry(279)?),
    };
    let (Some(offsets), Some(counts)) = (offsets, counts) else {
        return Ok(None);
    };
    let (Some(start), Some(count)) = (
        first_value(inner, &offsets, field, little_endian)?,
        first_value(inner, &counts, field, little_endian)?,
    ) else {
        return Ok(None);
    };
    let Some((frame, _)) = header_of(inner, start, count)? else {
        return Ok(None);
    };
    if !(9..=15).contains(&frame.precision) || bits.count == 0 || bits.count > MAX_SAMPLES {
        return Ok(None);
    }
    let at = if bits.count * 2 <= field {
        bits.value_at
    } else {
        inner.seek(SeekFrom::Start(bits.value_at))?;
        read_value(inner, field, little_endian)?
    };
    let patch = (0..bits.count.min(MAX_SAMPLES))
        .flat_map(|_| ordered(&16u16.to_be_bytes(), little_endian))
        .collect();
    Ok(Some((at, patch)))
}

pub(super) fn decoded_page<R: Read + Seek>(
    inner: &mut R,
    ifd_offset: u64,
    little_endian: bool,
    bigtiff: bool,
    length: u64,
    as_grey: bool,
) -> io::Result<Option<Vec<u8>>> {
    let (count_bytes, entry_bytes, field) = if bigtiff {
        (8usize, 20usize, 8usize)
    } else {
        (2, 12, 4)
    };
    inner.seek(SeekFrom::Start(ifd_offset))?;
    let entries = read_value(inner, count_bytes as u64, little_endian)?;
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
    if scalar(259) != Some(7) {
        return Ok(None);
    }
    let mut array = |tag: u16| -> io::Result<Option<Vec<u64>>> {
        let Some(entry) = find(tag) else {
            return Ok(None);
        };
        let size = match read_u16([entry[2], entry[3]], little_endian) {
            3 => 2usize,
            4 => 4,
            16 if bigtiff => 8,
            _ => return Err(damaged("TIFF strip or tile list has an unsupported type")),
        };
        let count = read_offset(&entry[4..4 + field], little_endian);
        let bytes = read_values(inner, entry, field, size, count, length, little_endian)?;
        Ok(Some(
            bytes
                .chunks_exact(size)
                .map(|value| read_offset(value, little_endian))
                .collect(),
        ))
    };
    let tiled = find(324).is_some();
    let (offsets_tag, counts_tag) = if tiled { (324, 325) } else { (273, 279) };
    let (Some(offsets), Some(counts)) = (array(offsets_tag)?, array(counts_tag)?) else {
        return Ok(None);
    };
    if offsets.len() != counts.len() {
        return Err(damaged(
            "TIFF strip offsets and byte counts differ in number",
        ));
    }
    if offsets
        .iter()
        .zip(&counts)
        .any(|(start, count)| *start == 0 || *count == 0)
    {
        return Ok(None);
    }
    let (Some(width), Some(height)) = (
        scalar(256).filter(|width| *width > 0),
        scalar(257).filter(|height| *height > 0),
    ) else {
        return Ok(None);
    };
    let (Some(&start), Some(&count)) = (offsets.first(), counts.first()) else {
        return Ok(None);
    };
    let Some((_, untransformed)) = header_of(inner, start, count)? else {
        return Ok(None);
    };
    let tables = match find(347) {
        Some(entry) if read_u16([entry[2], entry[3]], little_endian) == 7 => {
            let count = read_offset(&entry[4..4 + field], little_endian);
            read_values(inner, entry, field, 1, count, length, little_endian)?
        }
        _ => Vec::new(),
    };
    let samples = scalar(277).unwrap_or(1);
    if samples == 0 || samples > MAX_SAMPLES {
        return Err(damaged("TIFF sample count is out of range"));
    }
    let planes = if scalar(284) == Some(2) { samples } else { 1 };
    let chunks = geometry(width, height, planes, tiled, &offsets, &scalar)?;
    distinct_chunks(
        &offsets,
        &counts,
        tables.len() as u64,
        length,
        width.saturating_mul(height),
    )?;

    let first = read_chunk(inner, start, count, length)?;
    let frame = peek(&tables, &first)?;
    drop(first);
    let per_chunk = if planes > 1 { 1 } else { samples };
    if u64::from(frame.components) != per_chunk {
        return Err(damaged(
            "lossless JPEG components do not match the TIFF samples",
        ));
    }
    let container = u16::try_from(frame.bytes_per_sample() * 8).unwrap_or(16);
    let sizes: Vec<u64> = chunks
        .iter()
        .map(|(across, rows)| {
            across
                .checked_mul(*rows)
                .and_then(|pixels| pixels.checked_mul(per_chunk * frame.bytes_per_sample()))
                .ok_or_else(|| damaged("lossless JPEG page is too large"))
        })
        .collect::<io::Result<_>>()?;
    let data_bytes = sizes
        .iter()
        .try_fold(0u64, |total, size| total.checked_add(*size))
        .ok_or_else(|| damaged("lossless JPEG page is too large"))?;

    let wide = if bigtiff { 8 } else { 4 };
    let bits_bytes = samples as usize * 2;
    let array_bytes = offsets.len() * wide;
    let external_bits = bits_bytes > field;
    let external_arrays = array_bytes > field;
    let kept: Vec<&[u8]> = table
        .chunks_exact(entry_bytes)
        .filter(|entry| !REPLACED.contains(&tag_of(entry)))
        .collect();
    let ifd_bytes = count_bytes + (kept.len() + 4) * entry_bytes + field;
    let extra = if external_bits { bits_bytes } else { 0 }
        + if external_arrays { 2 * array_bytes } else { 0 };
    let base = length + 1;
    let data_start = base + (ifd_bytes + extra) as u64;
    if !bigtiff && data_start.saturating_add(data_bytes) > u64::from(u32::MAX) {
        return Err(damaged(
            "a classic TIFF page offset does not fit in 32 bits",
        ));
    }
    let positions: Vec<u64> = sizes
        .iter()
        .scan(data_start, |at, size| {
            let start = *at;
            *at += size;
            Some(start)
        })
        .collect();
    let pack = |values: &[u64]| -> Vec<u8> {
        values
            .iter()
            .flat_map(|value| ordered(&value.to_be_bytes()[8 - wide..], little_endian))
            .collect()
    };
    let (positions_bytes, sizes_bytes) = (pack(&positions), pack(&sizes));
    let array_at = base + (ifd_bytes + if external_bits { bits_bytes } else { 0 }) as u64;
    let entry = |tag: u16, kind: u16, count: u64, inline: &[u8], pointer: Option<u64>| {
        let mut bytes = ordered(&tag.to_be_bytes(), little_endian);
        bytes.extend(ordered(&kind.to_be_bytes(), little_endian));
        bytes.extend(ordered(&count.to_be_bytes()[8 - field..], little_endian));
        match pointer {
            Some(at) => bytes.extend(ordered(&at.to_be_bytes()[8 - field..], little_endian)),
            None => {
                let mut padded = [0u8; 8];
                padded[..inline.len()].copy_from_slice(inline);
                bytes.extend(&padded[..field]);
            }
        }
        bytes
    };
    let bits_values: Vec<u8> = (0..samples.min(MAX_SAMPLES))
        .flat_map(|_| ordered(&container.to_be_bytes(), little_endian))
        .collect();
    let list_kind = if bigtiff { 16 } else { 4 };
    let mut all: Vec<(u16, Vec<u8>)> = kept
        .iter()
        .map(|entry| {
            let mut bytes = entry.to_vec();
            let stored = read_u16([entry[4 + field], entry[5 + field]], little_endian);
            let photometric = match stored {
                _ if as_grey => Some(1u16),
                6 if untransformed && frame.components == 3 => Some(2),
                _ => None,
            };
            let short = read_u16([entry[2], entry[3]], little_endian) == 3;
            if let (262, true, Some(value)) = (tag_of(entry), short, photometric) {
                bytes[4 + field..6 + field]
                    .copy_from_slice(&ordered(&value.to_be_bytes(), little_endian));
            }
            (tag_of(entry), bytes)
        })
        .collect();
    all.push((
        258,
        entry(
            258,
            3,
            samples,
            &bits_values,
            external_bits.then_some(base + ifd_bytes as u64),
        ),
    ));
    all.push((
        259,
        entry(
            259,
            3,
            1,
            &ordered(&1u16.to_be_bytes(), little_endian),
            None,
        ),
    ));
    all.push((
        offsets_tag,
        entry(
            offsets_tag,
            list_kind,
            offsets.len() as u64,
            &positions_bytes,
            external_arrays.then_some(array_at),
        ),
    ));
    all.push((
        counts_tag,
        entry(
            counts_tag,
            list_kind,
            offsets.len() as u64,
            &sizes_bytes,
            external_arrays.then_some(array_at + array_bytes as u64),
        ),
    ));
    all.sort_by_key(|(tag, _)| *tag);
    let mut directory = ordered(
        &(all.len() as u64).to_be_bytes()[8 - count_bytes..],
        little_endian,
    );
    for (_, bytes) in &all {
        directory.extend(bytes);
    }
    directory.extend(&[0u8; 8][..field]);
    if external_bits {
        directory.extend(&bits_values);
    }
    if external_arrays {
        directory.extend(&positions_bytes);
        directory.extend(&sizes_bytes);
    }

    let mut overlay = charged_read_exact(
        &mut io::repeat(0),
        "lossless JPEG page",
        directory.len() as u64 + data_bytes,
    )?;
    overlay[..directory.len()].copy_from_slice(&directory);
    let mut at = directory.len();
    for (((start, count), expected), size) in offsets.iter().zip(&counts).zip(&chunks).zip(&sizes) {
        note_read(count + tables.len() as u64);
        let chunk = read_chunk(inner, *start, *count, length)?;
        let end = at + *size as usize;
        let decoded = decode(
            &tables,
            &chunk,
            *expected,
            little_endian,
            &mut overlay[at..end],
        )?;
        if decoded.precision != frame.precision || decoded.components != frame.components {
            return Err(damaged("lossless JPEG chunks disagree on precision"));
        }
        at = end;
    }
    Ok(Some(overlay))
}

fn geometry(
    width: u64,
    height: u64,
    planes: u64,
    tiled: bool,
    offsets: &[u64],
    scalar: &dyn Fn(u16) -> Option<u64>,
) -> io::Result<Vec<(u64, u64)>> {
    let tile = if tiled {
        let (Some(across), Some(down)) = (
            scalar(322).filter(|value| *value > 0),
            scalar(323).filter(|value| *value > 0),
        ) else {
            return Err(damaged("TIFF tile size is missing"));
        };
        Some((across, down))
    } else {
        None
    };
    let rows = scalar(278).unwrap_or(height).clamp(1, height);
    let per_plane = match tile {
        Some((across, down)) => width.div_ceil(across).saturating_mul(height.div_ceil(down)),
        None => height.div_ceil(rows),
    };
    if per_plane.saturating_mul(planes) != offsets.len() as u64 {
        return Err(damaged("TIFF strip or tile count does not fit its page"));
    }
    Ok(offsets
        .iter()
        .enumerate()
        .map(|(index, _)| {
            let band = index as u64 % per_plane;
            tile.unwrap_or_else(|| (width, rows.min(height - band * rows)))
        })
        .collect())
}

fn read_chunk<R: Read + Seek>(
    inner: &mut R,
    start: u64,
    count: u64,
    length: u64,
) -> io::Result<Vec<u8>> {
    if start.saturating_add(count) > length {
        return Err(io::ErrorKind::UnexpectedEof.into());
    }
    inner.seek(SeekFrom::Start(start))?;
    charged_read_exact(inner, "lossless JPEG chunk", count)
}

pub(crate) fn in_memory(bytes: &[u8]) -> io::Result<Option<Vec<u8>>> {
    let mut inner = io::Cursor::new(bytes);
    let Ok(layout) = Layout::read(&mut inner) else {
        return Ok(None);
    };
    let length = bytes.len() as u64;
    let Some(overlay) = decoded_page(
        &mut inner,
        layout.first_ifd,
        layout.little_endian,
        layout.bigtiff,
        length,
        false,
    )?
    else {
        return Ok(None);
    };
    let mut whole = charged_vec("lossless JPEG page", length + 1 + overlay.len() as u64)?;
    whole.extend_from_slice(bytes);
    whole.push(0);
    whole.extend(overlay);
    let pointer = if layout.bigtiff {
        ordered(&(length + 1).to_be_bytes(), layout.little_endian)
    } else {
        let at = u32::try_from(length + 1)
            .map_err(|_| damaged("a classic TIFF page offset does not fit in 32 bits"))?;
        ordered(&at.to_be_bytes(), layout.little_endian)
    };
    let at = if layout.bigtiff { 8 } else { 4 };
    whole[at..at + pointer.len()].copy_from_slice(&pointer);
    Ok(Some(whole))
}

pub(super) fn untransformed_rgb<R: Read + Seek, S: Read + Seek>(
    locator: &mut Decoder<R>,
    open: impl FnOnce() -> io::Result<S>,
) -> tiff::TiffResult<bool> {
    let (offsets, counts) = if locator.find_tag(Tag::TileOffsets)?.is_some() {
        (Tag::TileOffsets, Tag::TileByteCounts)
    } else {
        (Tag::StripOffsets, Tag::StripByteCounts)
    };
    let (Some(&start), Some(&count)) = (
        locator.get_tag_u64_vec(offsets)?.first(),
        locator.get_tag_u64_vec(counts)?.first(),
    ) else {
        return Ok(false);
    };
    Ok(header_of(&mut open()?, start, count)?.is_some_and(|(_, untransformed)| untransformed))
}
