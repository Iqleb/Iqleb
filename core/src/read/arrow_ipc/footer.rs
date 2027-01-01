use arrow::ipc::convert::fb_to_schema;
use arrow::ipc::{
    root_as_footer, root_as_message, Block, Endianness, Field as IpcField, Footer, Message,
    MetadataVersion, RecordBatch as IpcBatch, Type,
};
use std::borrow::Cow;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

use super::deltas::{dictionary_layouts, DeltaCopies, DELTA_COPY_LIMIT};
use super::errors::{
    decode_limit, ends_early, legacy_compression, over_limit, refuse, DAMAGED_COLUMN,
    DAMAGED_FOOTER, DAMAGED_MESSAGE,
};
use super::message::{count_slots, flatbuffer};
use crate::convert::admission::{too_large, MAX_BATCH_BYTES, MIB};
use crate::convert::resources::process_resources;
use crate::read::guard::{charged_repeat, charged_vec, Budget};
use crate::{Detail, IqlebError, Ours};

const MAGIC: &[u8] = b"ARROW1";
const CONTINUATION: [u8; 4] = [0xff; 4];
const HEADER_WINDOW: u64 = 256;
const SCAN_CHUNK: u64 = 64 * 1024;
const SCAN_LIMIT: u64 = 16 * MIB as u64;
const SCAN_OFFERS: usize = 4;
const SCHEMA_STAGE: &str = "Arrow IPC schema";
const METADATA_STAGE: &str = "Arrow IPC block metadata";
const SCHEMA_NODE_BYTES: u64 = 768;
const NO_COMPRESSION: i64 = -1;
const LEGACY_COMPRESSION_KEY: &str = "ARROW:experimental_compression";

fn is_legacy_compressed(message: &Message<'_>, batch: &IpcBatch<'_>) -> bool {
    message.version() == MetadataVersion::V4
        && batch.compression().is_none()
        && message.custom_metadata().is_some_and(|pairs| {
            pairs
                .iter()
                .any(|pair| pair.key() == Some(LEGACY_COMPRESSION_KEY))
        })
}

pub(super) fn read_at(file: &File, at: u64, len: usize) -> std::io::Result<Vec<u8>> {
    let mut file = file;
    if at.saturating_add(len as u64) > file.metadata()?.len() {
        return Err(std::io::ErrorKind::UnexpectedEof.into());
    }
    file.seek(SeekFrom::Start(at))?;
    let mut buf = vec![0; len];
    file.read_exact(&mut buf)?;
    Ok(buf)
}

fn null_fields<'a>(fields: impl IntoIterator<Item = IpcField<'a>>) -> usize {
    fields
        .into_iter()
        .map(|field| {
            usize::from(field.type_type() == Type::Null)
                + null_fields(field.children().into_iter().flatten())
        })
        .sum()
}

fn value_bits(field: IpcField<'_>) -> u128 {
    match field.type_type() {
        Type::Bool => 1,
        Type::Int => field.type_as_int().map_or(8, |t| t.bitWidth() as u128),
        Type::FixedSizeBinary => field
            .type_as_fixed_size_binary()
            .map_or(8, |t| 8 * t.byteWidth() as u128),
        Type::FloatingPoint => 16,
        Type::Utf8 | Type::Binary | Type::List | Type::Map => 32,
        Type::LargeUtf8 | Type::LargeBinary | Type::LargeList => 64,
        Type::Utf8View | Type::BinaryView => 128,
        _ => 8,
    }
}

fn run_end_row_bits<'a>(fields: impl IntoIterator<Item = IpcField<'a>>) -> u128 {
    fields
        .into_iter()
        .map(|field| match field.type_type() {
            Type::RunEndEncoded => field
                .children()
                .filter(|children| children.len() == 2)
                .map_or(0, |children| value_bits(children.get(1))),
            Type::Struct_ => run_end_row_bits(field.children().into_iter().flatten()),
            _ => 0,
        })
        .sum()
}

pub(super) fn schema_nodes<'a>(fields: impl IntoIterator<Item = IpcField<'a>>) -> u64 {
    fields
        .into_iter()
        .map(|field| 1 + schema_nodes(field.children().into_iter().flatten()))
        .sum()
}

pub(super) fn check_batch(
    path: &Path,
    file: &File,
    batch: &IpcBatch<'_>,
    body_start: u64,
    body_length: u64,
    null_columns: usize,
    run_end_bits: u128,
) -> Result<u64, IqlebError> {
    let rows = u128::try_from(batch.length()).map_err(|_| refuse(path, "negative row count"))?;
    let budget = process_resources().limits().1;
    let expanded = rows.saturating_mul(run_end_bits) / 8;
    if expanded > budget as u128 {
        let bytes = usize::try_from(expanded).unwrap_or(usize::MAX);
        return Err(too_large(
            path,
            "Arrow IPC run-end-encoded batch",
            bytes,
            budget,
        ));
    }
    if (rows + 1) * 4 * null_columns as u128 > MAX_BATCH_BYTES as u128 {
        return Err(refuse(path, "row count exceeds the batch size limit"));
    }
    if batch
        .nodes()
        .into_iter()
        .flatten()
        .any(|node| !(0..=node.length()).contains(&node.null_count()))
    {
        return Err(refuse(path, DAMAGED_COLUMN));
    }
    let compressed = batch.compression().is_some();
    let limit = decode_limit();
    let mut declared = 0u64;
    let mut plain = 0u64;
    for buffer in batch.buffers().into_iter().flatten() {
        let (Ok(offset), Ok(length)) = (
            u64::try_from(buffer.offset()),
            u64::try_from(buffer.length()),
        ) else {
            return Err(refuse(path, "negative buffer bounds"));
        };
        if offset
            .checked_add(length)
            .is_none_or(|end| end > body_length)
        {
            return Err(refuse(path, "buffer extends past its batch body"));
        }
        if compressed && length >= 8 {
            let prefix =
                read_at(file, body_start + offset, 8).map_err(|e| IqlebError::io(path, e))?;
            let size = i64::from_le_bytes(prefix.try_into().unwrap());
            if size != NO_COMPRESSION {
                let size = u64::try_from(size)
                    .map_err(|_| refuse(path, "compressed buffer declares a negative length"))?;
                declared = declared.saturating_add(size);
            } else {
                plain = plain.saturating_add(length - 8);
            }
        } else {
            plain = plain.saturating_add(length);
        }
    }
    if declared > limit as u64 {
        return Err(over_limit(path, declared, limit));
    }
    Ok(declared.saturating_add(plain))
}

fn block_bounds(
    path: &Path,
    block: &Block,
    footer_start: u64,
) -> Result<(u64, u64, u64), IqlebError> {
    let (Ok(offset), Ok(meta), Ok(body)) = (
        u64::try_from(block.offset()),
        u64::try_from(block.metaDataLength()),
        u64::try_from(block.bodyLength()),
    ) else {
        return Err(refuse(path, "negative block bounds"));
    };
    offset
        .checked_add(meta)
        .and_then(|start| start.checked_add(body))
        .filter(|&end| end <= footer_start)
        .ok_or_else(|| refuse(path, "block extends past the end of the file"))?;
    if meta < 8 || meta > MAX_BATCH_BYTES as u64 {
        return Err(refuse(path, "message length is out of range"));
    }
    Ok((offset, meta, body))
}

pub(super) fn preflight(
    path: &Path,
    file: &File,
    budget: &Budget,
) -> Result<Option<(u64, bool)>, IqlebError> {
    let io = |e| IqlebError::io(path, e);
    let file_len = file.metadata().map_err(io)?.len();
    let head = read_at(file, 0, file_len.min(4) as usize).map_err(io)?;
    let misnamed = match head.as_slice() {
        b"FEA1" => Some(
            "it is a Feather V1 file, and Iqleb reads Feather V2 (the Arrow IPC file format) — save it again with version 2.",
        ),
        [0xff, 0xff, 0xff, 0xff] => Some(
            "it is an Arrow IPC stream, and Iqleb reads the Arrow IPC file format (Feather V2) — save it as a file instead.",
        ),
        _ => None,
    };
    if let Some(detail) = misnamed {
        return Err(IqlebError::ReadFailed {
            path: path.display().to_string(),
            detail: Detail::ours(Ours::InputVariantUnsupported {
                message: detail.to_string(),
            }),
        });
    }
    if file_len == 0 {
        return Err(IqlebError::EmptyInput {
            path: path.display().to_string(),
            detail: Detail::None,
        });
    }
    if file_len >= MAGIC.len() as u64 {
        let starts = read_at(file, 0, MAGIC.len()).map_err(io)? == MAGIC;
        let tail = read_at(file, file_len - MAGIC.len() as u64, MAGIC.len()).map_err(io)?;
        let differing = tail.iter().zip(MAGIC).filter(|(a, b)| a != b).count();
        if starts && (file_len < 10 || differing > 1) {
            return Err(ends_early(path));
        }
    }
    if file_len < 10 {
        return Err(refuse(
            path,
            "the file is too short to be an Arrow IPC file",
        ));
    }
    if file_len < 16 {
        return Ok(None);
    }
    let tail = read_at(file, file_len - 10, 10).map_err(io)?;
    if &tail[4..] != MAGIC {
        return Ok(None);
    }
    let footer_len = i32::from_le_bytes(tail[..4].try_into().unwrap());
    let footer_len = u64::try_from(footer_len)
        .ok()
        .filter(|&len| len > 0 && len <= file_len - 10 && len <= MAX_BATCH_BYTES as u64)
        .ok_or_else(|| refuse(path, "footer length is out of range"))?;
    let footer_start = file_len - 10 - footer_len;
    let footer_bytes = read_at(file, footer_start, footer_len as usize).map_err(io)?;
    let footer = root_as_footer(&footer_bytes).map_err(|_| refuse(path, DAMAGED_FOOTER))?;
    let schema_fields = || {
        footer
            .schema()
            .and_then(|schema| schema.fields())
            .into_iter()
            .flatten()
    };
    budget.keep(
        SCHEMA_STAGE,
        footer_len.saturating_add(schema_nodes(schema_fields()).saturating_mul(SCHEMA_NODE_BYTES)),
    )?;
    let null_columns = null_fields(schema_fields());
    let run_end_bits = run_end_row_bits(schema_fields());
    let blocks = || {
        footer
            .recordBatches()
            .into_iter()
            .flatten()
            .chain(footer.dictionaries().into_iter().flatten())
    };
    let block_count = blocks().count() as u64;
    let mut spans = charged_vec::<(u64, u64)>(budget, "Arrow IPC block list", block_count)?;
    for block in blocks() {
        let (offset, meta, body) = block_bounds(path, block, footer_start)?;
        spans.push((offset, offset + meta + body));
    }
    spans.sort_unstable();
    if spans.windows(2).any(|pair| pair[1].0 < pair[0].1) {
        return Err(refuse(path, DAMAGED_FOOTER));
    }
    let mut rows = 0u64;
    let mut deltas = DeltaCopies::new(dictionary_layouts(schema_fields()));
    let mut any_realigned = false;
    let slots = count_slots(footer.schema());
    for block in blocks() {
        let (offset, meta, body) = block_bounds(path, block, footer_start)?;
        let body_start = offset + meta;
        let _metadata = charged_repeat(budget, METADATA_STAGE, 2, meta)?;
        let bytes = read_at(file, offset, meta as usize).map_err(io)?;
        let damaged = || refuse(path, DAMAGED_MESSAGE);
        let moved = flatbuffer(&bytes, bytes.len(), &slots).ok_or_else(damaged)?;
        any_realigned |= matches!(moved, Cow::Owned(_));
        let message = root_as_message(&moved).map_err(|_| damaged())?;
        if message.bodyLength() != block.bodyLength() {
            return Err(refuse(path, DAMAGED_FOOTER));
        }
        let record = message.header_as_record_batch();
        let batch = record
            .or_else(|| message.header_as_dictionary_batch().and_then(|d| d.data()))
            .ok_or_else(|| refuse(path, "block does not hold a record batch"))?;
        if is_legacy_compressed(&message, &batch) {
            return Err(legacy_compression(path));
        }
        let decoded = check_batch(
            path,
            file,
            &batch,
            body_start,
            body,
            null_columns,
            run_end_bits,
        )?;
        if let Some(dictionary) = message.header_as_dictionary_batch() {
            if !deltas.plausible(&dictionary, decoded) {
                return Err(refuse(path, DAMAGED_COLUMN));
            }
            deltas
                .charge_message(&dictionary, decoded)
                .map_err(|copied| {
                    too_large(
                        path,
                        "Arrow IPC delta dictionary copying",
                        usize::try_from(copied).unwrap_or(usize::MAX),
                        DELTA_COPY_LIMIT as usize,
                    )
                })?;
        }
        if let Some(record) = record {
            rows += u64::try_from(record.length()).unwrap_or(0);
        }
    }
    check_stream_layout(path, file, &footer, footer_start)?;
    Ok(Some((rows, any_realigned)))
}

fn find_message(
    path: &Path,
    file: &File,
    from: u64,
    to: u64,
    mut accept: impl FnMut(u64) -> Result<bool, IqlebError>,
) -> Result<Option<u64>, IqlebError> {
    let to = to.min(from.saturating_add(SCAN_LIMIT));
    let mut offered = 0;
    let mut at = from.next_multiple_of(8);
    while at < to {
        let chunk = read_at(file, at, (to - at).min(SCAN_CHUNK) as usize)
            .map_err(|e| IqlebError::io(path, e))?;
        for (index, word) in chunk.as_chunks::<8>().0.iter().enumerate() {
            let found = at + 8 * index as u64;
            if word[..4] != CONTINUATION {
                continue;
            }
            if offered == SCAN_OFFERS {
                return Ok(None);
            }
            offered += 1;
            if accept(found)? {
                return Ok(Some(found));
            }
        }
        at += SCAN_CHUNK;
    }
    Ok(None)
}

fn check_stream_layout(
    path: &Path,
    file: &File,
    footer: &Footer<'_>,
    footer_start: u64,
) -> Result<(), IqlebError> {
    let damaged = || refuse(path, DAMAGED_FOOTER);
    let io = |e| IqlebError::io(path, e);
    let batches = footer.recordBatches();
    let dictionaries = footer.dictionaries();
    let batch_count = batches.map_or(0, |listed| listed.len());
    let listed_first = batches
        .and_then(|listed| listed.iter().next())
        .into_iter()
        .chain(dictionaries.and_then(|listed| listed.iter().next()))
        .filter_map(|block| u64::try_from(block.offset()).ok())
        .min();
    let head = read_at(file, 0, footer_start.min(HEADER_WINDOW) as usize).map_err(io)?;
    let padding = head.strip_prefix(MAGIC).ok_or_else(damaged)?;
    let start = (MAGIC.len() + padding.iter().take_while(|&&b| b == 0).count()) as u64;
    let compare = |bytes: &[u8]| -> Result<bool, IqlebError> {
        let Some(first) = root_as_message(bytes)
            .ok()
            .and_then(|message| message.header_as_schema())
        else {
            return Ok(false);
        };
        let listed = footer.schema().ok_or_else(damaged)?;
        let little =
            first.endianness() == Endianness::Little && listed.endianness() == Endianness::Little;
        if little && fb_to_schema(first) != fb_to_schema(listed) {
            return Err(damaged());
        }
        Ok(true)
    };
    let bound = listed_first.unwrap_or(footer_start.saturating_sub(4));
    let skip = if head.get(start as usize..start as usize + 4) == Some(&CONTINUATION) {
        8
    } else {
        4
    };
    let prefixed = head
        .get(start as usize + skip - 4..start as usize + skip)
        .map(|length| {
            (
                start + skip as u64,
                u64::from(u32::from_le_bytes(length.try_into().unwrap())),
            )
        })
        .filter(|&(at, length)| length <= MAX_BATCH_BYTES as u64 && at + length <= bound);
    let mut schema_end = None;
    if let Some((at, length)) = prefixed {
        let bytes = read_at(file, at, length as usize).map_err(io)?;
        if compare(&bytes)? {
            schema_end = Some(at + length);
        }
    }
    let schema_end = match schema_end {
        Some(end) => end,
        None => find_message(path, file, start + 8, footer_start, |end| {
            compare(&read_at(file, start, (end - start) as usize).map_err(io)?)
        })?
        .unwrap_or(bound),
    };
    let (mut next_batch, mut next_dictionary, mut position) = (0, 0, schema_end);
    loop {
        let at = |block: Option<Block>| {
            block.filter(|block| u64::try_from(block.offset()) == Ok(position))
        };
        let block = if let Some(block) = at(batches
            .filter(|listed| next_batch < listed.len())
            .map(|listed| *listed.get(next_batch)))
        {
            next_batch += 1;
            block
        } else if let Some(block) = at(dictionaries
            .filter(|listed| next_dictionary < listed.len())
            .map(|listed| *listed.get(next_dictionary)))
        {
            next_dictionary += 1;
            block
        } else {
            break;
        };
        position +=
            u64::try_from(i64::from(block.metaDataLength()) + block.bodyLength()).unwrap_or(0);
    }
    if next_batch != batch_count {
        return Err(damaged());
    }
    let room = footer_start.saturating_sub(position).min(9) as usize;
    let marker = read_at(file, position, room).map_err(io)?;
    if !matches!(
        marker.as_slice(),
        [0xff, 0xff, 0xff, 0xff, 0, 0, 0, 0] | [0, 0, 0, 0]
    ) {
        return Err(damaged());
    }
    Ok(())
}
