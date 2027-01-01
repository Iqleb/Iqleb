use std::io::Read;

use parquet::basic::{Compression, PageType, Type as PhysicalType};

use super::page_header::PageHeaderLite;

const MAX_PREALLOCATED_BYTES: usize = 1 << 20;

pub(super) const MAX_CHECKED_PAGE_BYTES: u64 = 2 * 1024 * 1024;

const PLAIN: i32 = 0;
const BYTE_STREAM_SPLIT: i32 = 9;
const PLAIN_DICTIONARY: i32 = 2;
const RLE_DICTIONARY: i32 = 8;
const MAX_INDEX_BIT_WIDTH: u8 = 32;
const GROUP: usize = 8;

#[derive(Clone, Copy)]
pub(super) struct ColumnShape {
    pub(super) max_definition: i16,
    pub(super) max_repetition: i16,
    pub(super) physical_type: PhysicalType,
    pub(super) type_length: i32,
    pub(super) padded_values: bool,
    pub(super) dictionary_entries: Option<u32>,
}

impl ColumnShape {
    fn flat_required(&self) -> bool {
        self.max_definition == 0 && self.max_repetition == 0
    }

    fn fixed_plain_bytes(&self, values: usize) -> Option<usize> {
        match self.physical_type {
            PhysicalType::BOOLEAN => Some(values.div_ceil(8)),
            PhysicalType::INT32 | PhysicalType::FLOAT => Some(values * 4),
            PhysicalType::INT64 | PhysicalType::DOUBLE => Some(values * 8),
            PhysicalType::INT96 => Some(values * 12),
            PhysicalType::FIXED_LEN_BYTE_ARRAY => {
                Some(values * usize::try_from(self.type_length).ok()?)
            }
            PhysicalType::BYTE_ARRAY => None,
        }
    }
}

fn is_data_page(header: &PageHeaderLite) -> bool {
    header.type_ == PageType::DATA_PAGE as i32 || header.type_ == PageType::DATA_PAGE_V2 as i32
}

fn value_count(header: &PageHeaderLite) -> usize {
    header
        .num_values
        .map_or(0, |count| usize::try_from(count).unwrap_or(0))
}

pub(super) fn header_agrees(header: &PageHeaderLite, shape: &ColumnShape) -> bool {
    let values = value_count(header);
    if !is_data_page(header) || values == 0 {
        return true;
    }
    let mut levels = 0;
    if let Some([definition, repetition]) = header.v2_level_lengths {
        if (shape.max_definition > 0 && definition == 0)
            || (shape.max_repetition > 0 && repetition == 0)
        {
            return false;
        }
        levels = i64::from(definition) + i64::from(repetition);
    }
    if shape.flat_required()
        && !shape.padded_values
        && matches!(header.encoding, Some(PLAIN | BYTE_STREAM_SPLIT))
    {
        return shape
            .fixed_plain_bytes(values)
            .is_none_or(|bytes| bytes as i64 + levels == i64::from(header.uncompressed_page_size));
    }
    true
}

pub(super) fn v2_levels_agree(levels: &[u8], header: &PageHeaderLite, shape: &ColumnShape) -> bool {
    let values = value_count(header);
    let Some([definition, repetition]) = header.v2_level_lengths else {
        return true;
    };
    let (Ok(definition), Ok(repetition)) =
        (usize::try_from(definition), usize::try_from(repetition))
    else {
        return false;
    };
    let Some(repetition_stream) = levels.get(..repetition) else {
        return false;
    };
    let Some(definition_stream) = levels.get(repetition..repetition + definition) else {
        return false;
    };
    [
        (repetition_stream, shape.max_repetition),
        (definition_stream, shape.max_definition),
    ]
    .into_iter()
    .all(|(stream, max_level)| {
        if max_level == 0 {
            stream.is_empty() || is_one_run_of(stream, values)
        } else {
            run_values(
                stream,
                level_width(max_level),
                values,
                max_level as u32,
                false,
            )
            .is_some()
        }
    })
}

fn is_one_run_of(stream: &[u8], values: usize) -> bool {
    let mut run = 0usize;
    for (index, &byte) in stream.iter().enumerate() {
        let Some(part) = u32::try_from(index * 7)
            .ok()
            .and_then(|shift| usize::from(byte & 0x7f).checked_shl(shift))
        else {
            return false;
        };
        run |= part;
        if byte & 0x80 == 0 {
            return index + 1 == stream.len() && run & 1 == 0 && run >> 1 == values;
        }
    }
    false
}

fn level_width(max_level: i16) -> u8 {
    (16 - max_level.leading_zeros()) as u8
}

pub(super) fn body_agrees(page: &[u8], header: &PageHeaderLite, shape: &ColumnShape) -> bool {
    let values = value_count(header);
    let (mut at, mut present) = (0, values);
    for (is_definition, max_level) in [(false, shape.max_repetition), (true, shape.max_definition)]
    {
        if max_level == 0 {
            continue;
        }
        let Some(length) = page
            .get(at..at + 4)
            .map(|prefix| u32::from_le_bytes(prefix.try_into().unwrap()) as usize)
        else {
            return false;
        };
        let Some(stream) = page.get(at + 4..).and_then(|rest| rest.get(..length)) else {
            return false;
        };
        let Some(at_max) = run_values(
            stream,
            level_width(max_level),
            values,
            max_level as u32,
            false,
        ) else {
            return false;
        };
        if is_definition {
            present = at_max;
        }
        at += 4 + length;
    }
    let body = &page[at..];
    match header.encoding {
        Some(PLAIN) => shape.padded_values || plain_agrees(body, present, shape),
        Some(BYTE_STREAM_SPLIT) => {
            shape.padded_values
                || shape
                    .fixed_plain_bytes(present)
                    .is_none_or(|expected| body.len() == expected)
        }
        Some(PLAIN_DICTIONARY | RLE_DICTIONARY) => {
            present == 0
                || body.split_first().is_some_and(|(&width, indices)| {
                    width <= MAX_INDEX_BIT_WIDTH
                        && run_values(
                            indices,
                            width,
                            present,
                            shape
                                .dictionary_entries
                                .map_or(u32::MAX, |entries| entries.max(1) - 1),
                            true,
                        )
                        .is_some()
                })
        }
        _ => true,
    }
}

fn plain_agrees(body: &[u8], present: usize, shape: &ColumnShape) -> bool {
    if let Some(expected) = shape.fixed_plain_bytes(present) {
        return body.len() == expected;
    }
    let (mut at, mut entries) = (0usize, 0usize);
    while at < body.len() {
        let Some(prefix) = body.get(at..at + 4) else {
            return false;
        };
        at = at.saturating_add(4 + u32::from_le_bytes(prefix.try_into().unwrap()) as usize);
        entries += 1;
    }
    at == body.len() && entries == present
}

fn run_values(
    stream: &[u8],
    width: u8,
    values: usize,
    max: u32,
    trailing_ok: bool,
) -> Option<usize> {
    let width = usize::from(width);
    let (mut at, mut seen, mut at_max) = (0usize, 0usize, 0usize);
    while at < stream.len() {
        let (mut header, mut shift) = (0usize, 0u32);
        loop {
            let byte = *stream.get(at)?;
            at += 1;
            header |= (shift < usize::BITS).then(|| usize::from(byte & 0x7f) << shift)?;
            shift += 7;
            if byte & 0x80 == 0 {
                break;
            }
        }
        let run = header >> 1;
        if values > 0 && seen == values && run > 0 {
            let padding = !trailing_ok
                && header & 1 == 1
                && run
                    .checked_mul(width)
                    .and_then(|bytes| at.checked_add(bytes))
                    == Some(stream.len());
            if !padding {
                return None;
            }
            break;
        }
        if header & 1 == 1 {
            let bytes = run.checked_mul(width)?;
            let counted = run.saturating_mul(GROUP).min(values - seen);
            let whole = at.checked_add(bytes)?;
            if whole > stream.len() && run != counted.div_ceil(GROUP) {
                return None;
            }
            let end = whole.min(stream.len());
            let packed = stream.get(at..end)?;
            if packed.len() * 8 < counted * width {
                return None;
            }
            at = end;
            for index in 0..counted {
                let value = (0..width).fold(0u64, |value, bit| {
                    let position = index * width + bit;
                    value | u64::from(packed[position / 8] >> (position % 8) & 1) << bit
                });
                if value > u64::from(max) {
                    return None;
                }
                at_max += usize::from(value == u64::from(max));
                seen += 1;
            }
        } else {
            let Some(value_bytes) = stream.get(at..at.checked_add(width.div_ceil(8))?) else {
                if trailing_ok
                    && seen == values
                    && header == 0
                    && stream[at..].iter().all(|&byte| byte == 0)
                {
                    break;
                }
                return None;
            };
            at += value_bytes.len();
            let value = value_bytes
                .iter()
                .rev()
                .fold(0u64, |value, &byte| value << 8 | u64::from(byte));
            let take = run.min(values - seen);
            if take > 0 && value > u64::from(max) {
                return None;
            }
            if value == u64::from(max) {
                at_max += take;
            }
            seen += take;
        }
    }
    (seen == values).then_some(at_max)
}

pub(super) fn inflate(codec: Compression, input: Vec<u8>, size: usize) -> Option<Vec<u8>> {
    let page = match codec {
        Compression::UNCOMPRESSED => input,
        Compression::SNAPPY => {
            let mut page = vec![0; size];
            let written = snap::raw::Decoder::new()
                .decompress(&input, &mut page)
                .ok()?;
            page.truncate(written);
            page
        }
        Compression::LZ4_RAW => lz4_flex::block::decompress(&input, size).ok()?,
        Compression::ZSTD(_) => zstd::bulk::decompress(&input, size).ok()?,
        Compression::GZIP(_) => {
            let mut page = Vec::with_capacity(size.min(MAX_PREALLOCATED_BYTES));
            flate2::read::GzDecoder::new(input.as_slice())
                .take(size as u64 + 1)
                .read_to_end(&mut page)
                .ok()?;
            page
        }
        _ => return None,
    };
    (page.len() == size).then_some(page)
}
