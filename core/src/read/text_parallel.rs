//! Parallel decoding for large text inputs.

mod ahead;
mod ordered;
mod plan;
mod reader;
mod scan;
mod sizing;
mod stamp;

pub(crate) use ahead::DecodeAhead;
pub(crate) use ordered::run_chunks;
#[cfg(test)]
pub(crate) use plan::ParallelPlan;
pub(crate) use plan::{plan_after, plan_capped};
#[cfg(test)]
pub(crate) use reader::range_reader;
pub(crate) use reader::RangeReader;
pub(crate) use sizing::{
    chunks_decode_within_limit, chunks_hold_floor_rows, collect_chunk, decode_batch_rows,
    decode_chunk_rows, eligible, json_chunk_records, sequential_batch_rows, ChunkBuffer,
    TEXT_MEMORY_BYTES,
};
#[cfg(test)]
pub(crate) use stamp::{after_first_pass, AFTER_FIRST_PASS, AFTER_STAMP};
pub(crate) use stamp::{changed_or, ensure_unchanged, guard_until_end, stamp, FileStamp};

use super::BATCH_SIZE;

#[cfg(test)]
mod tests;
