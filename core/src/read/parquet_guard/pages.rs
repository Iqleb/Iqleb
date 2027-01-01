use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

use parquet::basic::{Compression, PageType, Type as PhysicalType};
use parquet::file::metadata::ParquetMetaData;

use super::batch_rows::{counted_columns, rows_within};
use super::levels::{
    body_agrees, header_agrees, inflate, v2_levels_agree, ColumnShape, MAX_CHECKED_PAGE_BYTES,
};
use super::list_elements::{check_nested_elements, nested_element_bytes};
use super::list_rows::{may_exceed, page_levels, row_elements_in_chunk_at_most, ListRows};
use super::page_charge::{Held, PageCharge};
use super::page_header::{read_page_header, PageHeaderLite};
use super::page_integrity::{
    delta_page_widest, is_delta_page, page_crc_matches, stored_size_agrees,
};
use super::protocol::{is_truncated, SliceProtocol};
use crate::convert::admission::too_large;
use crate::convert::resources::process_resources;
use crate::read::guard::batch_charge_limit;
use crate::read::parquet::widest_plain_value;
use crate::read::BATCH_SIZE;
use crate::{Detail, IqlebError, Ours};

pub(super) const MAX_PAGE_HEADER_BYTES: u64 = 16 * 1024 * 1024;

pub(super) const INITIAL_HEADER_READ_BYTES: usize = 128;

pub(super) const MAX_PAGE_UNCOMPRESSED_BYTES: i32 = 1024 * 1024 * 1024;

const LEVEL_BYTES: u64 = 4;

const BIT_PACKED_ENCODING: i32 = 4;

const DICTIONARY_OFFSET_BYTES: u64 = 8;

const PLAIN_ENCODING: i32 = 0;

const DELTA_LENGTH_BYTE_ARRAY_ENCODING: i32 = 6;

const DELTA_BYTE_ARRAY_ENCODING: i32 = 7;

const LENGTH_PREFIX_BYTES: u64 = 4;

const LONGEST_VALUE_COPIES: u64 = 4;

const BYTE_ARRAY_COPIES: u64 = 3;

const DELTA_BYTE_ARRAY_COPIES: u64 = 4;

const UNFLAGGED_WRITER_PREFIX: &str = "parquet-cpp version ";

const PADDING_WRITER_PREFIX: &str = "fastparquet-python version ";

#[allow(clippy::manual_range_patterns)]
fn is_supported_page_type(type_: i32) -> bool {
    matches!(type_, 0 | 1 | 2 | 3)
}

fn dictionary_agrees(header: &PageHeaderLite, shape: &ColumnShape) -> bool {
    shape.physical_type != PhysicalType::FIXED_LEN_BYTE_ARRAY
        || header
            .num_values
            .and_then(|count| usize::try_from(count).ok())
            .zip(usize::try_from(shape.type_length).ok())
            .is_none_or(|(count, length)| {
                count.checked_mul(length) == usize::try_from(header.uncompressed_page_size).ok()
            })
}

pub(super) fn min_plain_entry_bits(physical_type: PhysicalType, type_length: i32) -> i64 {
    match physical_type {
        PhysicalType::BOOLEAN => 1,
        PhysicalType::INT32 | PhysicalType::FLOAT | PhysicalType::BYTE_ARRAY => 32,
        PhysicalType::INT64 | PhysicalType::DOUBLE => 64,
        PhysicalType::INT96 => 96,
        PhysicalType::FIXED_LEN_BYTE_ARRAY => 8 * i64::from(type_length.max(1)),
    }
}

type PageHeaders = (Vec<u64>, u64, Option<usize>);

pub(crate) fn check_page_headers<R: Read + Seek>(
    path: &Path,
    file: &mut R,
    metadata: &ParquetMetaData,
) -> Result<PageHeaders, IqlebError> {
    page_headers_within(path, file, metadata, batch_charge_limit())
}

pub(super) fn page_headers_within<R: Read + Seek>(
    path: &Path,
    file: &mut R,
    metadata: &ParquetMetaData,
    batch_limit: u64,
) -> Result<PageHeaders, IqlebError> {
    let mut blocks = counted_columns(metadata, batch_limit);
    let file_len = file
        .seek(SeekFrom::End(0))
        .map_err(|e| IqlebError::io(path, e))?;
    let budget = process_resources().limits().1 as u64;
    let flags_lie = metadata
        .file_metadata()
        .created_by()
        .is_some_and(|writer| writer.starts_with(UNFLAGGED_WRITER_PREFIX));
    let padded_values = metadata
        .file_metadata()
        .created_by()
        .is_some_and(|writer| writer.starts_with(PADDING_WRITER_PREFIX));
    let mut compressed_flags = Vec::new();
    let batch_rows = metadata
        .row_groups()
        .iter()
        .fold(0i64, |rows, group| {
            rows.saturating_add(group.num_rows().max(0))
        })
        .min(BATCH_SIZE as i64) as u64;
    let mut page_charge = PageCharge::new(metadata.file_metadata().schema_descr().num_columns());
    let mut compared = vec![false; metadata.file_metadata().schema_descr().num_columns()];
    let mut widest_values: Vec<u64> = compared.iter().map(|_| 0).collect();
    let mut ranges: Vec<(u64, u64)> = metadata
        .row_groups()
        .iter()
        .flat_map(|group| group.columns())
        .filter_map(|column| {
            let (start, length) = column.byte_range();
            start
                .checked_add(length)
                .filter(|&end| length > 0 && end <= file_len)
                .map(|end| (start, end))
        })
        .collect();
    ranges.sort_unstable();
    let overlapping = ranges.windows(2).any(|pair| pair[1].0 < pair[0].1);
    for (row_group_index, row_group) in metadata.row_groups().iter().enumerate() {
        for (index, column) in row_group.columns().iter().enumerate() {
            let descriptor = column.column_descr();
            let fixed_bytes = batch_rows.saturating_mul(descriptor.type_length().max(0) as u64);
            if column.column_type() == PhysicalType::FIXED_LEN_BYTE_ARRAY && fixed_bytes > budget {
                return Err(over_budget(
                    path,
                    "Parquet fixed-length column",
                    fixed_bytes,
                    budget,
                ));
            }
            if column.column_type() == PhysicalType::FIXED_LEN_BYTE_ARRAY && batch_rows > 0 {
                widest_values[index] = widest_values[index].max(descriptor.type_length() as u64);
            }
            let repeated = descriptor.max_rep_level() > 0;
            let mut shape = ColumnShape {
                max_definition: descriptor.max_def_level(),
                max_repetition: descriptor.max_rep_level(),
                physical_type: column.column_type(),
                type_length: descriptor.type_length(),
                padded_values,
                dictionary_entries: None,
            };
            let mut first_data_page = true;
            let mut list_rows = (repeated
                && may_exceed(
                    row_elements_in_chunk_at_most(column.num_values(), row_group.num_rows()),
                    min_plain_entry_bits(column.column_type(), descriptor.type_length()) as u64 / 8,
                    budget,
                ))
            .then(ListRows::default);
            let (mut offset, mut remaining) = column.byte_range();
            let chunk_start = offset;
            let codec = column.compression();
            let chunk_num_values = column.num_values();
            let dictionary_entry_bits =
                min_plain_entry_bits(column.column_type(), column.column_descr().type_length());
            if offset
                .checked_add(remaining)
                .is_none_or(|end| end > file_len)
            {
                return invalid_page_header(path, Ours::ParquetFooterDamaged);
            }
            let mut held = Held::default();
            while remaining > 0 {
                file.seek(SeekFrom::Start(offset))
                    .map_err(|e| IqlebError::io(path, e))?;
                let window = remaining.min(MAX_PAGE_HEADER_BYTES) as usize;
                let mut header_buf: Vec<u8> = Vec::new();
                let (header, header_len) = loop {
                    let read_len = (header_buf.len() * 2)
                        .max(INITIAL_HEADER_READ_BYTES)
                        .min(window)
                        - header_buf.len();
                    if read_len == 0 {
                        return invalid_page_header(path, Ours::ParquetHeaderOverBudget);
                    }
                    let filled = header_buf.len();
                    header_buf.resize(filled + read_len, 0);
                    file.read_exact(&mut header_buf[filled..])
                        .map_err(|e| IqlebError::io(path, e))?;
                    let mut protocol = SliceProtocol::new(&header_buf);
                    match read_page_header(&mut protocol) {
                        Ok(header) => break (header, header_buf.len() - protocol.buf.len()),
                        Err(e)
                            if is_truncated(&e)
                                && (header_buf.len() < window || protocol.buf.is_empty()) => {}
                        Err(e) => return invalid_page_header(path, overrun(&e.to_string())),
                    }
                };
                if overlapping && offset == chunk_start {
                    return invalid_page_header(path, Ours::ParquetFooterDamaged);
                }
                let compressed = validate_page(
                    path,
                    &header,
                    remaining - header_len as u64,
                    codec,
                    chunk_num_values,
                    dictionary_entry_bits,
                )?;
                check_level_encodings(
                    path,
                    &header,
                    descriptor.max_def_level(),
                    descriptor.max_rep_level(),
                )?;
                let entry_bytes = dictionary_entry_bits as u64 / 8;
                let body_at = offset + header_len as u64;
                let mut block = blocks.get_mut(index).and_then(Option::as_mut);
                if list_rows.is_some() || block.is_some() {
                    let levels = page_levels(
                        path,
                        file,
                        (body_at, compressed),
                        &header,
                        codec,
                        descriptor.max_rep_level(),
                        if block.is_some() {
                            budget
                        } else {
                            2 * MAX_CHECKED_PAGE_BYTES
                        },
                    )?;
                    if let Some(levels) = levels {
                        if let Some(rows) = list_rows.as_mut() {
                            rows.page(path, &levels, entry_bytes, budget)?;
                        }
                        if let Some(block) = block.as_mut() {
                            block.page(&levels);
                        }
                    }
                    if let Some(block) = block.filter(|_| {
                        column.column_type() == PhysicalType::BYTE_ARRAY
                            && (header.type_ == PageType::DICTIONARY_PAGE as i32
                                || header.encoding == Some(PLAIN_ENCODING))
                    }) {
                        let widest = if header.type_ == PageType::DICTIONARY_PAGE as i32 {
                            delta_page_bytes(path, file, body_at, compressed, &header, budget)?
                                .and_then(|raw| {
                                    inflate(codec, raw, header.uncompressed_page_size as usize)
                                })
                                .map_or(header.uncompressed_page_size as u64, |page| {
                                    widest_plain_value(&page)
                                })
                                .min(batch_limit / BATCH_SIZE as u64)
                        } else {
                            plain_bytes_per_value(&header)
                        };
                        block.holds_values_of(widest);
                    }
                }
                let dictionary_copied = column.column_type() != PhysicalType::FIXED_LEN_BYTE_ARRAY;
                let memory = PageMemory {
                    repeated,
                    entry_bytes,
                    dictionary_copied,
                    byte_array: column.column_type() == PhysicalType::BYTE_ARRAY,
                };
                check_page_memory(path, &header, memory, budget)?;
                check_nested_elements(path, &header, descriptor.max_rep_level(), budget)?;
                held.page(
                    &header,
                    page_memory_bytes(&header, memory)
                        .max(nested_element_bytes(&header, descriptor.max_rep_level())),
                );
                if let Some(expected) = header.crc {
                    if !page_crc_matches(path, file, body_at, compressed, expected)? {
                        return invalid_page_header(
                            path,
                            Ours::ParquetPageChecksumMismatch {
                                column: descriptor.path().string(),
                                row_group: row_group_index as u64,
                            },
                        );
                    }
                }
                if !stored_size_agrees(path, file, body_at, compressed, &header, codec)? {
                    return invalid_page_header(
                        path,
                        overrun("page size contradicts its stored length"),
                    );
                }
                if header.type_ == PageType::DICTIONARY_PAGE as i32 {
                    shape.dictionary_entries =
                        header.num_values.and_then(|n| u32::try_from(n).ok());
                    if !padded_values && !dictionary_agrees(&header, &shape) {
                        return invalid_page_header(
                            path,
                            overrun(
                                "dictionary page size contradicts the fixed length of its values",
                            ),
                        );
                    }
                }
                let data_page = header.type_ == PageType::DATA_PAGE as i32
                    || header.type_ == PageType::DATA_PAGE_V2 as i32;
                let mut body_agrees = true;
                if first_data_page && data_page && !compared[index] {
                    let verdict =
                        page_body_agrees(path, file, body_at, compressed, &header, codec, &shape)?;
                    compared[index] = verdict.is_some();
                    body_agrees = verdict.unwrap_or(true);
                }
                if data_page && is_delta_page(&header) {
                    let widest =
                        delta_page_bytes(path, file, body_at, compressed, &header, budget)?
                            .map_or(Some(header.uncompressed_page_size as u64), |raw| {
                                delta_page_widest(raw, &header, codec, &shape)
                            });
                    let Some(widest) = widest else {
                        return invalid_page_header(
                            path,
                            Ours::ParquetDeltaLengthsInvalid {
                                column: descriptor.path().string(),
                                row_group: row_group_index as u64,
                            },
                        );
                    };
                    widest_values[index] = widest_values[index].max(widest);
                    if let Some(block) = blocks.get_mut(index).and_then(Option::as_mut) {
                        block.holds_values_of(widest);
                    }
                }
                if data_page
                    && header.encoding == Some(PLAIN_ENCODING)
                    && column.column_type() == PhysicalType::BYTE_ARRAY
                {
                    widest_values[index] = widest_values[index].max(plain_bytes_per_value(&header));
                }
                if !header_agrees(&header, &shape) || !body_agrees {
                    return invalid_page_header(path, Ours::ParquetFooterDamaged);
                }
                first_data_page &= !data_page;
                if let Some(at) = header.uncompressed_flag_at.filter(|_| flags_lie) {
                    compressed_flags.push(offset + at as u64);
                }
                offset += header_len as u64 + compressed;
                remaining -= header_len as u64 + compressed;
            }
            if let Some(block) = blocks.get_mut(index).and_then(Option::as_mut) {
                block.end_row();
            }
            page_charge.column(&held);
        }
        page_charge.end_group();
    }
    page_charge.admit(path)?;
    Ok((
        compressed_flags,
        widest_values.iter().sum(),
        rows_within(&blocks, batch_limit),
    ))
}

pub(super) fn plain_bytes_per_value(header: &PageHeaderLite) -> u64 {
    let values = header.num_values.map_or(1, |n| n.max(1) as u64);
    (header.uncompressed_page_size as u64).div_ceil(values)
}

pub(super) fn validate_page(
    path: &Path,
    header: &PageHeaderLite,
    body_room: u64,
    codec: Compression,
    chunk_num_values: i64,
    dictionary_entry_bits: i64,
) -> Result<u64, IqlebError> {
    if !is_supported_page_type(header.type_) {
        return invalid_page_header(path, overrun("unsupported page type"));
    }
    let compressed = u64::try_from(header.compressed_page_size)
        .map_err(|_| invalid_page_header_value(path, overrun("negative compressed page size")))?;
    if header.uncompressed_page_size < 0
        || (codec == Compression::UNCOMPRESSED
            && header.uncompressed_page_size != header.compressed_page_size)
        || compressed > body_room
        || max_expansion(codec).is_some_and(|ratio| {
            header.uncompressed_page_size as u64 > compressed.saturating_mul(ratio)
        })
    {
        return invalid_page_header(path, overrun("invalid page size"));
    }
    let count_fits = match header.num_values {
        None => header.type_ == PageType::INDEX_PAGE as i32,
        Some(num_values) if num_values < 0 => false,
        Some(num_values) if header.type_ == PageType::DICTIONARY_PAGE as i32 => {
            i64::from(num_values).saturating_mul(dictionary_entry_bits)
                <= 8 * i64::from(header.uncompressed_page_size)
        }
        Some(num_values) => i64::from(num_values) <= chunk_num_values,
    };
    if !count_fits {
        return invalid_page_header(path, overrun("invalid page value count"));
    }
    if let Some(level_bytes) = header.v2_levels_byte_length {
        if header.type_ != PageType::DATA_PAGE_V2 as i32
            || level_bytes < 0
            || u64::try_from(level_bytes).unwrap_or(u64::MAX) > compressed
        {
            return invalid_page_header(path, overrun("invalid v2 level byte length"));
        }
    }
    Ok(compressed)
}

fn check_level_encodings(
    path: &Path,
    header: &PageHeaderLite,
    max_definition: i16,
    max_repetition: i16,
) -> Result<(), IqlebError> {
    let [definition, repetition] = header.level_encodings;
    let packed = |encoding: Option<i32>, max_level: i16| {
        max_level > 0 && encoding == Some(BIT_PACKED_ENCODING)
    };
    if packed(definition, max_definition) || packed(repetition, max_repetition) {
        return invalid_page_header(path, Ours::ParquetBitPackedLevels);
    }
    Ok(())
}

fn max_expansion(codec: Compression) -> Option<u64> {
    match codec {
        Compression::SNAPPY => Some(22),
        Compression::LZ4 | Compression::LZ4_RAW => Some(256),
        Compression::GZIP(_) => Some(1032),
        Compression::ZSTD(_) => Some(1 << 16),
        Compression::BROTLI(_) => Some(1 << 21),
        _ => None,
    }
}

#[derive(Clone, Copy)]
pub(super) struct PageMemory {
    pub(super) repeated: bool,
    pub(super) entry_bytes: u64,
    pub(super) dictionary_copied: bool,
    pub(super) byte_array: bool,
}

pub(super) fn page_memory_bytes(header: &PageHeaderLite, memory: PageMemory) -> u64 {
    let values = header.num_values.map_or(0, |n| n as u64);
    let page = header.uncompressed_page_size as u64;
    let mut bytes = page;
    if header.type_ == PageType::DICTIONARY_PAGE as i32 {
        let offsets = values * DICTIONARY_OFFSET_BYTES;
        let longest = page.saturating_sub(values.saturating_mul(LENGTH_PREFIX_BYTES));
        bytes += if memory.dictionary_copied {
            offsets
                .max(page)
                .saturating_add(longest.saturating_mul(LONGEST_VALUE_COPIES))
        } else {
            offsets
        };
    } else {
        let data_page = header.type_ == PageType::DATA_PAGE as i32
            || header.type_ == PageType::DATA_PAGE_V2 as i32;
        let copies = match header.encoding {
            Some(DELTA_BYTE_ARRAY_ENCODING) => DELTA_BYTE_ARRAY_COPIES,
            Some(PLAIN_ENCODING | DELTA_LENGTH_BYTE_ARRAY_ENCODING) => BYTE_ARRAY_COPIES,
            _ => 1,
        };
        if memory.byte_array && data_page {
            bytes = page.saturating_mul(copies);
        }
        if memory.repeated {
            bytes = bytes.max(values * (memory.entry_bytes + LEVEL_BYTES));
        }
    }
    bytes
}

pub(super) fn check_page_memory(
    path: &Path,
    header: &PageHeaderLite,
    memory: PageMemory,
    budget: u64,
) -> Result<(), IqlebError> {
    let bytes = page_memory_bytes(header, memory);
    let exceeded = [
        (
            header.uncompressed_page_size > MAX_PAGE_UNCOMPRESSED_BYTES,
            MAX_PAGE_UNCOMPRESSED_BYTES as u64,
        ),
        (bytes > budget, budget),
    ];
    match exceeded
        .iter()
        .filter(|(over, _)| *over)
        .map(|(_, limit)| *limit)
        .min()
    {
        Some(limit) => Err(over_budget(path, "Parquet page", bytes, limit)),
        None => Ok(()),
    }
}

pub(super) fn checked_page_bytes<R: Read + Seek>(
    path: &Path,
    file: &mut R,
    at: u64,
    compressed: u64,
    header: &PageHeaderLite,
) -> Result<Option<Vec<u8>>, IqlebError> {
    let size = header.uncompressed_page_size as u64;
    if size > MAX_CHECKED_PAGE_BYTES || compressed > MAX_CHECKED_PAGE_BYTES {
        return Ok(None);
    }
    read_page(path, file, at, compressed).map(Some)
}

pub(super) fn delta_page_bytes<R: Read + Seek>(
    path: &Path,
    file: &mut R,
    at: u64,
    compressed: u64,
    header: &PageHeaderLite,
    budget: u64,
) -> Result<Option<Vec<u8>>, IqlebError> {
    let size = header.uncompressed_page_size as u64;
    if size.saturating_add(compressed) > budget {
        return Ok(None);
    }
    read_page(path, file, at, compressed).map(Some)
}

fn read_page<R: Read + Seek>(
    path: &Path,
    file: &mut R,
    at: u64,
    compressed: u64,
) -> Result<Vec<u8>, IqlebError> {
    file.seek(SeekFrom::Start(at))
        .map_err(|e| IqlebError::io(path, e))?;
    let mut raw = vec![0; compressed as usize];
    file.read_exact(&mut raw)
        .map_err(|e| IqlebError::io(path, e))?;
    Ok(raw)
}

pub(super) fn page_body_agrees<R: Read + Seek>(
    path: &Path,
    file: &mut R,
    at: u64,
    compressed: u64,
    header: &PageHeaderLite,
    codec: Compression,
    shape: &ColumnShape,
) -> Result<Option<bool>, IqlebError> {
    let size = header.uncompressed_page_size as u64;
    let Some(raw) = checked_page_bytes(path, file, at, compressed, header)? else {
        return Ok(None);
    };
    if header.type_ == PageType::DATA_PAGE_V2 as i32 {
        return Ok(Some(v2_levels_agree(&raw, header, shape)));
    }
    Ok(Some(
        inflate(codec, raw, size as usize).is_none_or(|page| body_agrees(&page, header, shape)),
    ))
}

pub(super) fn over_budget(path: &Path, stage: &str, bytes: u64, budget: u64) -> IqlebError {
    too_large(
        path,
        stage,
        usize::try_from(bytes).unwrap_or(usize::MAX),
        usize::try_from(budget).unwrap_or(usize::MAX),
    )
}

fn overrun(message: &str) -> Ours {
    Ours::ParquetHeaderOverruns {
        message: message.to_owned(),
    }
}

fn invalid_page_header<T>(path: &Path, detail: Ours) -> Result<T, IqlebError> {
    Err(invalid_page_header_value(path, detail))
}

fn invalid_page_header_value(path: &Path, detail: Ours) -> IqlebError {
    IqlebError::InvalidData {
        path: path.display().to_string(),
        expected: Detail::name("Parquet"),
        detail: Detail::ours(detail),
    }
}

#[cfg(feature = "fuzzing")]
pub fn fuzz_walk_page_header(bytes: &[u8]) -> Result<(), IqlebError> {
    let mut protocol = SliceProtocol::new(bytes);
    let header = read_page_header(&mut protocol)
        .map_err(|e| invalid_page_header_value(Path::new("fuzz"), overrun(&e.to_string())))?;
    validate_page(
        Path::new("fuzz"),
        &header,
        u64::MAX / 4,
        Compression::SNAPPY,
        i64::MAX / 4,
        1,
    )?;
    Ok(())
}
