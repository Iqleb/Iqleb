use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

use parquet::basic::{Compression, PageType};

use super::levels::inflate;
use super::page_header::PageHeaderLite;
use super::pages::{delta_page_bytes, over_budget};
use crate::nested::MAX_NESTED_CELL_BYTES;
use crate::read::guard::{charged_read_exact, Budget};
use crate::IqlebError;

const MIN_RENDERED_ELEMENT_BYTES: u64 = 2;
const VALUE_COPIES: u64 = 3;
const LEVEL_AND_OFFSET_BYTES: u64 = 20;
const LENGTH_PREFIX_BYTES: usize = 4;

pub(super) fn list_element_bytes(entry_bytes: u64) -> u64 {
    entry_bytes
        .saturating_mul(VALUE_COPIES)
        .saturating_add(LEVEL_AND_OFFSET_BYTES)
}

pub(super) fn row_elements_in_chunk_at_most(values: i64, rows: i64) -> u64 {
    u64::try_from(values.saturating_sub(rows.max(1) - 1).max(0)).unwrap_or(0)
}

fn exceeded(elements: u64, entry_bytes: u64, budget: u64) -> Option<(u64, u64)> {
    let rendered = elements
        .saturating_mul(MIN_RENDERED_ELEMENT_BYTES)
        .saturating_add(1);
    let charged = elements.saturating_mul(list_element_bytes(entry_bytes));
    let cell_limit = MAX_NESTED_CELL_BYTES as u64;
    [
        (rendered > cell_limit).then_some((rendered, cell_limit)),
        (charged > budget).then_some((charged, budget)),
    ]
    .into_iter()
    .flatten()
    .min_by_key(|&(_, limit)| limit)
}

pub(super) fn may_exceed(bound: u64, entry_bytes: u64, budget: u64) -> bool {
    exceeded(bound, entry_bytes, budget).is_some()
}

pub(super) fn check_list_row(
    path: &Path,
    elements: u64,
    entry_bytes: u64,
    budget: u64,
) -> Result<(), IqlebError> {
    match exceeded(elements, entry_bytes, budget) {
        None => Ok(()),
        Some((bytes, limit)) => Err(over_budget(path, "Parquet list row", bytes, limit)),
    }
}

#[derive(Default)]
pub(super) struct ListRows {
    open: u64,
    longest: u64,
}

impl ListRows {
    fn push(&mut self, level: u64, count: u64) {
        if count == 0 {
            return;
        }
        if level == 0 {
            self.longest = self.longest.max(self.open);
            self.open = 1;
            if count > 1 {
                self.longest = self.longest.max(1);
            }
        } else {
            self.open = self.open.saturating_add(count);
        }
    }

    pub(super) fn widest(&self) -> u64 {
        self.longest.max(self.open)
    }

    pub(super) fn feed(&mut self, stream: &[u8], width: u8, values: usize) -> bool {
        runs(stream, width, values, |level, count| {
            self.push(level, count)
        })
        .is_some()
    }

    pub(super) fn page(
        &mut self,
        path: &Path,
        levels: &PageLevels,
        entry_bytes: u64,
        budget: u64,
    ) -> Result<(), IqlebError> {
        let counted = levels
            .stream
            .as_ref()
            .is_some_and(|stream| self.feed(stream, levels.width, levels.values));
        if counted {
            return check_list_row(path, self.widest(), entry_bytes, budget);
        }
        *self = Self::default();
        check_list_row(path, levels.values as u64, entry_bytes, budget)
    }
}

pub(super) struct PageLevels {
    pub(super) stream: Option<Vec<u8>>,
    pub(super) width: u8,
    pub(super) values: usize,
}

pub(super) fn page_levels<R: Read + Seek>(
    path: &Path,
    file: &mut R,
    body: (u64, u64),
    header: &PageHeaderLite,
    codec: Compression,
    max_repetition: i16,
    cap: u64,
) -> Result<Option<PageLevels>, IqlebError> {
    let data_page =
        header.type_ == PageType::DATA_PAGE as i32 || header.type_ == PageType::DATA_PAGE_V2 as i32;
    let values = header
        .num_values
        .map_or(0, |n| usize::try_from(n).unwrap_or(0));
    if !data_page || values == 0 {
        return Ok(None);
    }
    Ok(Some(PageLevels {
        stream: repetition_stream(path, file, body, header, codec, cap)?,
        width: (16 - max_repetition.leading_zeros()) as u8,
        values,
    }))
}

fn repetition_stream<R: Read + Seek>(
    path: &Path,
    file: &mut R,
    (body_at, compressed): (u64, u64),
    header: &PageHeaderLite,
    codec: Compression,
    cap: u64,
) -> Result<Option<Vec<u8>>, IqlebError> {
    let mut read_at = |at: u64, length: u64| -> Result<Option<Vec<u8>>, IqlebError> {
        if length > cap || length > compressed {
            return Ok(None);
        }
        file.seek(SeekFrom::Start(at))
            .map_err(|e| IqlebError::io(path, e))?;
        let budget = Budget::for_conversion(path);
        let bytes = charged_read_exact(file, &budget, "Parquet list row", length)?;
        Ok(Some(bytes.to_vec()))
    };
    if header.type_ == PageType::DATA_PAGE_V2 as i32 {
        let Some([_, repetition]) = header.v2_level_lengths else {
            return Ok(None);
        };
        return match u64::try_from(repetition) {
            Ok(length) => read_at(body_at, length),
            Err(_) => Ok(None),
        };
    }
    if codec == Compression::UNCOMPRESSED {
        let Some(prefix) = read_at(body_at, LENGTH_PREFIX_BYTES as u64)? else {
            return Ok(None);
        };
        let length = u64::from(u32::from_le_bytes(prefix.try_into().unwrap()));
        return read_at(
            body_at + LENGTH_PREFIX_BYTES as u64,
            length.min(compressed + 1),
        );
    }
    let Some(raw) = delta_page_bytes(path, file, body_at, compressed, header, cap)? else {
        return Ok(None);
    };
    let size = header.uncompressed_page_size as usize;
    let Some(page) = inflate(codec, raw, size) else {
        return Ok(None);
    };
    let Some(prefix) = page.get(..LENGTH_PREFIX_BYTES) else {
        return Ok(None);
    };
    let length = u32::from_le_bytes(prefix.try_into().unwrap()) as usize;
    Ok(page
        .get(LENGTH_PREFIX_BYTES..)
        .and_then(|rest| rest.get(..length))
        .map(<[u8]>::to_vec))
}

pub(super) fn runs(
    stream: &[u8],
    width: u8,
    values: usize,
    mut run: impl FnMut(u64, u64),
) -> Option<()> {
    let width = usize::from(width);
    let (mut at, mut seen) = (0usize, 0usize);
    while at < stream.len() && seen < values {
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
        let count = header >> 1;
        if header & 1 == 1 {
            let counted = count.checked_mul(8)?.min(values - seen);
            let end = at.checked_add(count.checked_mul(width)?)?;
            let packed = stream.get(at..end.min(stream.len()))?;
            if packed.len() * 8 < counted * width {
                return None;
            }
            at = end.min(stream.len());
            for index in 0..counted {
                let value = (0..width).fold(0u64, |value, bit| {
                    let position = index * width + bit;
                    value | u64::from(packed[position / 8] >> (position % 8) & 1) << bit
                });
                run(value, 1);
            }
            seen += counted;
        } else {
            let value_bytes = stream.get(at..at.checked_add(width.div_ceil(8))?)?;
            at += value_bytes.len();
            let value = value_bytes
                .iter()
                .rev()
                .fold(0u64, |value, &byte| value << 8 | u64::from(byte));
            let take = count.min(values - seen);
            run(value, take as u64);
            seen += take;
        }
    }
    (seen == values).then_some(())
}
