use std::fs::File;
use std::io::{Read, Seek, SeekFrom};

use parquet::basic::PageType;
use parquet::file::metadata::{ColumnChunkMetaData, ParquetMetaData};

use super::page_header::{read_page_header, PageHeaderLite};
use super::pages::{INITIAL_HEADER_READ_BYTES, MAX_PAGE_HEADER_BYTES};
use super::protocol::{is_truncated, SliceProtocol};

const TRAILER_BYTES: u64 = 8;

const READ_BLOCK_BYTES: usize = 4096;

const READS_PER_FILE_BYTE: u64 = 8;

#[cfg(test)]
thread_local! {
    pub(super) static WALK_STEPS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

fn footer_start(file: &mut File) -> Option<u64> {
    let len = file.metadata().ok()?.len();
    let mut trailer = [0u8; TRAILER_BYTES as usize];
    file.seek(SeekFrom::Start(len.checked_sub(TRAILER_BYTES)?))
        .ok()?;
    file.read_exact(&mut trailer).ok()?;
    let metadata_len = u32::from_le_bytes(trailer[0..4].try_into().ok()?) as u64;
    len.checked_sub(TRAILER_BYTES + metadata_len)
}

pub(super) fn header_at(
    file: &mut File,
    offset: u64,
    limit: u64,
    allowance: &mut u64,
) -> Option<(PageHeaderLite, u64)> {
    if *allowance == 0 {
        return None;
    }
    let window = limit
        .checked_sub(offset)?
        .min(MAX_PAGE_HEADER_BYTES)
        .min((*allowance).max(INITIAL_HEADER_READ_BYTES as u64)) as usize;
    file.seek(SeekFrom::Start(offset)).ok()?;
    let mut buf: Vec<u8> = Vec::new();
    let mut block = [0u8; READ_BLOCK_BYTES];
    loop {
        let target = (buf.len() * 2).max(INITIAL_HEADER_READ_BYTES).min(window);
        if target == buf.len() {
            return None;
        }
        while buf.len() < target {
            let wanted = (target - buf.len()).min(READ_BLOCK_BYTES);
            let got = file.read(&mut block[..wanted]).ok()?;
            if got == 0 {
                return None;
            }
            buf.extend_from_slice(&block[..got]);
            *allowance = allowance.saturating_sub(got as u64);
            #[cfg(test)]
            WALK_STEPS.with(|steps| steps.set(steps.get() + got));
        }
        let mut protocol = SliceProtocol::new(&buf);
        match read_page_header(&mut protocol) {
            Ok(header) => return Some((header, (buf.len() - protocol.buf.len()) as u64)),
            Err(e) if is_truncated(&e) => continue,
            Err(_) => return None,
        }
    }
}

fn page_follows(file: &mut File, offset: u64, limit: u64, allowance: &mut u64) -> bool {
    header_at(file, offset, limit, allowance).is_some_and(|(header, header_len)| {
        u64::try_from(header.compressed_page_size)
            .ok()
            .and_then(|body| offset.checked_add(header_len)?.checked_add(body))
            .is_some_and(|end| end <= limit)
    })
}

fn walked_length(
    file: &mut File,
    column: &ColumnChunkMetaData,
    limit: u64,
    allowance: &mut u64,
) -> Option<i64> {
    let start = column
        .dictionary_page_offset()
        .unwrap_or_else(|| column.data_page_offset());
    let wanted = column.num_values();
    let declared = column.compressed_size();
    if wanted <= 0 || start < 0 || declared < 0 {
        return None;
    }
    let (start, declared) = (start as u64, declared as u64);
    let declared_end = start.checked_add(declared)?;
    let (mut offset, mut last_start, mut values) = (start, start, 0i64);
    while values < wanted {
        let (header, header_len) = header_at(file, offset, limit, allowance)?;
        let end = offset
            .checked_add(header_len)?
            .checked_add(u64::try_from(header.compressed_page_size).ok()?)?;
        if end > limit {
            return None;
        }
        let data_page = header.type_ == PageType::DATA_PAGE as i32
            || header.type_ == PageType::DATA_PAGE_V2 as i32;
        if data_page {
            values += i64::from(u32::try_from(header.num_values?).ok()?);
        } else if header.type_ != PageType::DICTIONARY_PAGE as i32 {
            return None;
        }
        last_start = offset;
        offset = end;
    }
    let bounded = if offset <= declared_end {
        !page_follows(file, offset, limit, allowance)
    } else {
        declared_end > last_start
    };
    (values == wanted && offset != declared_end && bounded)
        .then(|| i64::try_from(offset - start).ok())
        .flatten()
}

pub(crate) fn walked_extents(
    file: &mut File,
    metadata: ParquetMetaData,
) -> parquet::errors::Result<ParquetMetaData> {
    let Some(limit) = footer_start(file) else {
        return Ok(metadata);
    };
    let mut allowance = limit
        .saturating_mul(READS_PER_FILE_BYTE)
        .saturating_add(MAX_PAGE_HEADER_BYTES);
    let mut lengths = Vec::new();
    for group in metadata.row_groups() {
        let walked: Vec<Option<i64>> = group
            .columns()
            .iter()
            .map(|column| walked_length(file, column, limit, &mut allowance))
            .collect();
        lengths.push(walked);
    }
    if lengths.iter().flatten().all(Option::is_none) {
        return Ok(metadata);
    }
    let groups = metadata
        .row_groups()
        .iter()
        .zip(&lengths)
        .map(|(group, walked)| {
            let columns = group
                .columns()
                .iter()
                .zip(walked)
                .map(|(column, length)| match length {
                    Some(length) => column
                        .clone()
                        .into_builder()
                        .set_total_compressed_size(*length)
                        .build(),
                    None => Ok(column.clone()),
                })
                .collect::<parquet::errors::Result<Vec<_>>>()?;
            group
                .clone()
                .into_builder()
                .set_column_metadata(columns)
                .build()
        })
        .collect::<parquet::errors::Result<Vec<_>>>()?;
    Ok(ParquetMetaData::new(
        metadata.file_metadata().clone(),
        groups,
    ))
}
