use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

use flate2::Crc;
use parquet::basic::{Compression, PageType, Type as PhysicalType};

use super::delta::{well_formed, widest_prefixed_value, widest_suffix_length};
use super::levels::{inflate, ColumnShape};
use super::page_header::PageHeaderLite;
use crate::IqlebError;

const DELTA_BINARY_PACKED: i32 = 5;
const DELTA_LENGTH_BYTE_ARRAY: i32 = 6;
const DELTA_BYTE_ARRAY: i32 = 7;
const CRC_CHUNK_BYTES: usize = 64 * 1024;
const SNAPPY_PREAMBLE_BYTES: usize = 5;
const GZIP_TRAILER_BYTES: u64 = 4;
const ZSTD_FRAME_HEADER_BYTES: usize = 18;
const ZSTD_MAGIC: [u8; 4] = [0x28, 0xb5, 0x2f, 0xfd];

pub(super) fn page_crc_matches<R: Read + Seek>(
    path: &Path,
    file: &mut R,
    at: u64,
    length: u64,
    expected: i32,
) -> Result<bool, IqlebError> {
    file.seek(SeekFrom::Start(at))
        .map_err(|e| IqlebError::io(path, e))?;
    let mut body = file.by_ref().take(length);
    let mut chunk = [0u8; CRC_CHUNK_BYTES];
    let mut crc = Crc::new();
    loop {
        let read = body.read(&mut chunk).map_err(|e| IqlebError::io(path, e))?;
        if read == 0 {
            break;
        }
        crc.update(&chunk[..read]);
    }
    Ok(crc.amount() as u64 == length && crc.sum() == expected as u32)
}

pub(super) fn stored_size_agrees<R: Read + Seek>(
    path: &Path,
    file: &mut R,
    at: u64,
    compressed: u64,
    header: &PageHeaderLite,
    codec: Compression,
) -> Result<bool, IqlebError> {
    let sized_page = [
        PageType::DATA_PAGE as i32,
        PageType::DICTIONARY_PAGE as i32,
        PageType::DATA_PAGE_V2 as i32,
    ]
    .contains(&header.type_);
    if !sized_page || header.uncompressed_flag_at.is_some() {
        return Ok(true);
    }
    let levels = header
        .v2_levels_byte_length
        .map_or(0, |bytes| u64::try_from(bytes).unwrap_or(0));
    let values = compressed.saturating_sub(levels);
    if values == 0 {
        return Ok(true);
    }
    let declared = u64::try_from(header.uncompressed_page_size)
        .ok()
        .and_then(|size| size.checked_sub(levels));
    let stored = match codec {
        Compression::SNAPPY => snappy_length(path, file, at + levels, values)?,
        Compression::GZIP(_) => gzip_length(path, file, at + levels, values)?,
        Compression::ZSTD(_) => zstd_length(path, file, at + levels, values)?,
        _ => return Ok(true),
    };
    Ok(match stored {
        Stored::Absent => true,
        Stored::Unreadable => false,
        Stored::Length(length) => Some(length) == declared,
    })
}

enum Stored {
    Length(u64),
    Absent,
    Unreadable,
}

fn read_up_to<R: Read + Seek>(
    path: &Path,
    file: &mut R,
    at: u64,
    buffer: &mut [u8],
) -> Result<usize, IqlebError> {
    file.seek(SeekFrom::Start(at))
        .map_err(|e| IqlebError::io(path, e))?;
    file.read(buffer).map_err(|e| IqlebError::io(path, e))
}

fn snappy_length<R: Read + Seek>(
    path: &Path,
    file: &mut R,
    at: u64,
    values: u64,
) -> Result<Stored, IqlebError> {
    let mut preamble = [0u8; SNAPPY_PREAMBLE_BYTES];
    let got = read_up_to(path, file, at, &mut preamble)?;
    let read = got.min(values.min(SNAPPY_PREAMBLE_BYTES as u64) as usize);
    Ok(snap::raw::decompress_len(&preamble[..read])
        .map_or(Stored::Unreadable, |length| Stored::Length(length as u64)))
}

fn gzip_length<R: Read + Seek>(
    path: &Path,
    file: &mut R,
    at: u64,
    values: u64,
) -> Result<Stored, IqlebError> {
    if values < GZIP_TRAILER_BYTES {
        return Ok(Stored::Absent);
    }
    let mut trailer = [0u8; GZIP_TRAILER_BYTES as usize];
    let got = read_up_to(path, file, at + values - GZIP_TRAILER_BYTES, &mut trailer)?;
    Ok(if got < trailer.len() {
        Stored::Absent
    } else {
        Stored::Length(u64::from(u32::from_le_bytes(trailer)))
    })
}

fn zstd_length<R: Read + Seek>(
    path: &Path,
    file: &mut R,
    at: u64,
    values: u64,
) -> Result<Stored, IqlebError> {
    let mut head = [0u8; ZSTD_FRAME_HEADER_BYTES];
    let got = read_up_to(path, file, at, &mut head)?;
    let head = &head[..got.min(values.min(ZSTD_FRAME_HEADER_BYTES as u64) as usize)];
    if head.len() < 5 || head[..4] != ZSTD_MAGIC {
        return Ok(Stored::Absent);
    }
    let descriptor = head[4];
    let single_segment = descriptor & 0x20 != 0;
    let size_bytes = match descriptor >> 6 {
        0 => usize::from(single_segment),
        1 => 2,
        2 => 4,
        _ => 8,
    };
    if size_bytes == 0 {
        return Ok(Stored::Absent);
    }
    let dictionary_bytes = [0, 1, 2, 4][usize::from(descriptor & 3)];
    let from = 5 + usize::from(!single_segment) + dictionary_bytes;
    let Some(field) = head.get(from..from + size_bytes) else {
        return Ok(Stored::Absent);
    };
    let mut bytes = [0u8; 8];
    bytes[..size_bytes].copy_from_slice(field);
    let size = u64::from_le_bytes(bytes);
    Ok(Stored::Length(if size_bytes == 2 {
        size + 256
    } else {
        size
    }))
}

pub(super) fn is_delta_page(header: &PageHeaderLite) -> bool {
    matches!(
        header.encoding,
        Some(DELTA_BINARY_PACKED | DELTA_LENGTH_BYTE_ARRAY | DELTA_BYTE_ARRAY)
    )
}

fn values_of(
    mut raw: Vec<u8>,
    header: &PageHeaderLite,
    codec: Compression,
    shape: &ColumnShape,
) -> Option<Vec<u8>> {
    let size = usize::try_from(header.uncompressed_page_size).ok()?;
    if let Some(levels) = header.v2_levels_byte_length {
        let levels = usize::try_from(levels).ok()?;
        let values = raw.split_off(levels);
        if header.uncompressed_flag_at.is_some() {
            return (codec == Compression::UNCOMPRESSED).then_some(values);
        }
        return inflate(codec, values, size.checked_sub(levels)?);
    }
    let mut page = inflate(codec, raw, size)?;
    let mut at = 0usize;
    for max_level in [shape.max_repetition, shape.max_definition] {
        if max_level > 0 {
            let prefix = page.get(at..at + 4)?;
            at += 4 + u32::from_le_bytes(prefix.try_into().ok()?) as usize;
        }
    }
    page.get(..at)?;
    page.drain(..at);
    Some(page)
}

pub(super) fn delta_page_widest(
    raw: Vec<u8>,
    header: &PageHeaderLite,
    codec: Compression,
    shape: &ColumnShape,
) -> Option<u64> {
    let Some(values) = values_of(raw, header, codec, shape) else {
        return Some(header.uncompressed_page_size.max(0) as u64);
    };
    let count = header
        .num_values
        .map_or(0, |n| u64::try_from(n).unwrap_or(0));
    match (header.encoding, shape.physical_type) {
        (Some(DELTA_BINARY_PACKED), PhysicalType::INT32) => well_formed(&values, 32, count),
        (Some(DELTA_BINARY_PACKED), PhysicalType::INT64) => well_formed(&values, 64, count),
        (Some(DELTA_LENGTH_BYTE_ARRAY), PhysicalType::BYTE_ARRAY) => {
            return widest_suffix_length(&values, count)
        }
        (Some(DELTA_BYTE_ARRAY), PhysicalType::BYTE_ARRAY) => {
            return widest_prefixed_value(&values, count)
        }
        (Some(DELTA_BYTE_ARRAY), PhysicalType::FIXED_LEN_BYTE_ARRAY) => {
            return widest_prefixed_value(&values, count)
                .map(|widest| widest.max(shape.type_length.max(0) as u64));
        }
        _ => true,
    }
    .then_some(0)
}
