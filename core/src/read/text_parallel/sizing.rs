use arrow::array::RecordBatch;
use arrow::datatypes::DataType;
use std::path::Path;

use crate::convert::admission::{batch_bytes, too_large, Credit, MIB};
use crate::format::Compression;
use crate::IqlebError;

const MIN_SPLIT_BYTES: u64 = 8 * 1024 * 1024;

const TARGET_CHUNK_BYTES: u64 = 512 * 1024;

const MAX_JOBS: usize = 256;

pub(super) const SCAN_BUFFER_BYTES: usize = 256 * 1024;

pub(super) const CHANNEL_HEADROOM: usize = 4;

pub(super) const PLAN_BYTES: usize = 8 * MIB;
pub(super) const PLANNED_CHUNK_BYTES: usize = std::mem::size_of::<u64>()
    + std::mem::size_of::<(u64, usize)>()
    + std::mem::size_of::<(u64, u64, usize)>();
pub(crate) const TEXT_MEMORY_BYTES: usize = 512 * MIB;
pub(super) const DECODED_CHUNK_BYTES: usize = 16 * MIB;
const TEXT_COLUMN_RESERVE: usize = 1024;
const SEQUENTIAL_BATCH_CELLS: usize = 1 << 20;
const JSON_CELL_BYTES: usize = 12;
const SEQUENTIAL_FLOOR_ROWS: usize = 16;
const TEXT_CELL_BYTES: usize = 4;
const TYPED_CELL_BYTES: usize = 8;

pub(super) type BatchResult = Result<RecordBatch, IqlebError>;
pub(super) type DecodedChunk = (Credit, Vec<BatchResult>);

pub(super) fn chunk_charge(start: u64, end: u64) -> Option<usize> {
    usize::try_from(end.checked_sub(start)?)
        .ok()?
        .checked_mul(128)?
        .checked_add(2 * DECODED_CHUNK_BYTES)
}

fn text_column_count(schema: &arrow::datatypes::Schema) -> usize {
    schema
        .fields()
        .iter()
        .filter(|f| matches!(f.data_type(), DataType::Utf8 | DataType::LargeUtf8))
        .count()
}

fn text_reserve(schema: &arrow::datatypes::Schema) -> usize {
    text_column_count(schema).saturating_mul(TEXT_COLUMN_RESERVE)
}

pub(crate) fn decode_batch_rows(schema: &arrow::datatypes::Schema) -> usize {
    let columns = schema.fields().len().max(1);
    (DECODED_CHUNK_BYTES.saturating_sub(text_reserve(schema)) / 128 / columns)
        .clamp(1, super::BATCH_SIZE)
}

pub(crate) fn sequential_batch_rows(schema: &arrow::datatypes::Schema) -> usize {
    let rows = decode_batch_rows(schema);
    if rows >= SEQUENTIAL_FLOOR_ROWS {
        return rows;
    }
    let columns = schema.fields().len().max(1);
    rows.max(SEQUENTIAL_BATCH_CELLS / columns)
        .clamp(SEQUENTIAL_FLOOR_ROWS, super::BATCH_SIZE)
}

pub(crate) fn chunks_hold_floor_rows(columns: usize) -> bool {
    let row_bytes = (columns as u64).saturating_mul(2);
    TARGET_CHUNK_BYTES / row_bytes.max(1) >= SEQUENTIAL_FLOOR_ROWS as u64
}

pub(crate) fn chunks_decode_within_limit(schema: &arrow::datatypes::Schema) -> bool {
    let columns = schema.fields().len().max(1);
    let text = text_column_count(schema);
    let reserve = text_reserve(schema);
    let chunk_rows = usize::try_from(TARGET_CHUNK_BYTES).unwrap_or(usize::MAX) / columns + 1;
    let batches = chunk_rows.div_ceil(decode_chunk_rows(schema));
    let cell_bytes = text.saturating_mul(TEXT_CELL_BYTES).saturating_add(
        columns
            .saturating_sub(text)
            .saturating_mul(TYPED_CELL_BYTES),
    );
    batches
        .saturating_mul(reserve.saturating_add(reserve / 8))
        .saturating_add(chunk_rows.saturating_mul(cell_bytes))
        <= DECODED_CHUNK_BYTES
}

pub(crate) fn json_chunk_records(schema: &arrow::datatypes::Schema) -> usize {
    let columns = schema.fields().len().max(1);
    let per_row = columns.saturating_mul(JSON_CELL_BYTES + 128 / decode_batch_rows(schema));
    DECODED_CHUNK_BYTES / per_row
}

pub(crate) fn decode_chunk_rows(schema: &arrow::datatypes::Schema) -> usize {
    let rows = decode_batch_rows(schema);
    if text_reserve(schema).saturating_mul(2) <= DECODED_CHUNK_BYTES {
        return rows;
    }
    let columns = schema.fields().len().max(1);
    let chunk_rows = usize::try_from(TARGET_CHUNK_BYTES).unwrap_or(usize::MAX) / columns + 1;
    rows.max(chunk_rows).min(super::BATCH_SIZE)
}

pub(crate) struct ChunkBuffer {
    batches: Vec<BatchResult>,
    bytes: usize,
}

impl ChunkBuffer {
    pub fn new() -> Self {
        Self {
            batches: Vec::new(),
            bytes: 0,
        }
    }

    pub fn push(&mut self, path: &Path, batch: BatchResult) -> bool {
        let payload = batch.as_ref().map(batch_bytes).unwrap_or(0);
        let bytes = self
            .bytes
            .saturating_add(payload)
            .saturating_add(std::mem::size_of::<BatchResult>());
        if bytes > DECODED_CHUNK_BYTES {
            self.batches.clear();
            self.batches.push(Err(too_large(
                path,
                "decoded text chunk",
                bytes,
                DECODED_CHUNK_BYTES,
            )));
            return false;
        }
        let more = batch.is_ok();
        self.batches.reserve_exact(1);
        self.batches.push(batch);
        self.bytes = bytes;
        more
    }

    pub fn finish(self) -> Vec<BatchResult> {
        self.batches
    }
}

pub(crate) fn collect_chunk(
    path: &Path,
    batches: impl Iterator<Item = BatchResult>,
) -> Vec<BatchResult> {
    let mut out = ChunkBuffer::new();
    for batch in batches {
        if !out.push(path, batch) {
            break;
        }
    }
    out.finish()
}

pub(super) fn env_u64(key: &str) -> Option<u64> {
    std::env::var(key).ok()?.trim().parse().ok()
}

pub(super) fn min_split_bytes() -> u64 {
    env_u64("IQLEB_TEXT_PARALLEL_MIN_BYTES").unwrap_or(MIN_SPLIT_BYTES)
}

pub(super) fn target_chunk_bytes() -> u64 {
    env_u64("IQLEB_TEXT_PARALLEL_CHUNK_BYTES")
        .unwrap_or(TARGET_CHUNK_BYTES)
        .max(1)
}

pub(super) fn desired_jobs() -> usize {
    let derived = std::thread::available_parallelism()
        .map(|n| crate::convert::text_parquet_jobs(n.get()).0)
        .unwrap_or(1);
    let desired = match std::env::var("IQLEB_TEXT_PARALLEL_JOBS") {
        Ok(raw) => raw
            .trim()
            .parse::<usize>()
            .map(|n| n.clamp(1, MAX_JOBS))
            .unwrap_or(derived.min(MAX_JOBS)),
        Err(_) => derived.min(MAX_JOBS),
    };
    crate::convert::resources::current()
        .map_or(desired, |allocation| desired.min(allocation.text_jobs))
}

pub(crate) fn eligible(path: &Path) -> bool {
    !Compression::from_path(path).is_compressed()
        && std::fs::metadata(path)
            .is_ok_and(|metadata| metadata.is_file() && metadata.len() >= min_split_bytes())
}
