use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::reader::read_at;
use super::scan::scan_record_ends;
use super::sizing::{
    chunk_charge, desired_jobs, min_split_bytes, target_chunk_bytes, PLANNED_CHUNK_BYTES,
    PLAN_BYTES, SCAN_BUFFER_BYTES, TEXT_MEMORY_BYTES,
};
use crate::format::Compression;

const MAX_PREALLOCATED_CHUNKS: usize = 64 * 1024;

pub(crate) struct ParallelPlan {
    pub(super) path: PathBuf,
    pub(super) file: Arc<File>,
    pub ranges: Vec<(u64, u64, usize)>,
    pub jobs: usize,
}

pub(crate) fn plan_after(
    path: &Path,
    skip_first_record: bool,
    csv_delimiter: Option<u8>,
    directive_len: u64,
) -> std::io::Result<Option<ParallelPlan>> {
    plan_capped(
        path,
        skip_first_record,
        csv_delimiter,
        directive_len,
        usize::MAX,
    )
}

pub(crate) fn plan_capped(
    path: &Path,
    skip_first_record: bool,
    csv_delimiter: Option<u8>,
    directive_len: u64,
    max_chunk_records: usize,
) -> std::io::Result<Option<ParallelPlan>> {
    if max_chunk_records == 0 {
        return Ok(None);
    }
    if crate::convert::resources::current().is_some_and(|allocation| allocation.text_jobs == 0) {
        return Ok(None);
    }
    if Compression::from_path(path).is_compressed() {
        return Ok(None);
    }
    let file = File::open(path)?;
    let metadata = file.metadata()?;
    if !metadata.is_file() {
        return Ok(None);
    }
    let file_len = metadata.len();
    if file_len < min_split_bytes() {
        return Ok(None);
    }
    let jobs = desired_jobs();
    let bom_len = leading_bom_len(&file)? + directive_len;

    let requested = (file_len / target_chunk_bytes()).max(1).max(jobs as u64);
    let Some(chunk_count) = bounded_chunk_count(requested) else {
        return Ok(None);
    };

    let mut targets: Vec<u64> = Vec::with_capacity((chunk_count + 1).min(MAX_PREALLOCATED_CHUNKS));
    if skip_first_record {
        targets.push(1);
    }
    for i in 1..chunk_count as u64 {
        let t = (u128::from(file_len) * u128::from(i) / chunk_count as u128) as u64;
        if t > 0 {
            targets.push(t);
        }
    }
    targets.sort_unstable();
    targets.dedup();

    let Some(ends) = scan_record_ends(&file, &targets, csv_delimiter, bom_len, max_chunk_records)?
    else {
        return Ok(None);
    };

    let (data_start, split_ends) = if skip_first_record {
        (
            *ends.first().expect("skip_first_record adds one target"),
            &ends[1..],
        )
    } else {
        ((bom_len, 0), &ends[..])
    };

    let mut ranges = Vec::with_capacity((split_ends.len() + 1).min(MAX_PREALLOCATED_CHUNKS));
    let (mut start, mut records_before) = data_start;
    for &(end, records) in split_ends {
        if end > start {
            ranges.push((start, end, records_before));
            (start, records_before) = (end, records);
        }
    }
    if file_len > start {
        ranges.push((start, file_len, records_before));
    }
    if ranges.len() < 2 {
        return Ok(None);
    }
    if ranges.iter().any(|&(start, end, _)| {
        chunk_charge(start, end).is_none_or(|bytes| bytes > TEXT_MEMORY_BYTES - PLAN_BYTES)
    }) {
        return Ok(None);
    }
    let jobs = jobs.min(ranges.len());
    Ok(Some(ParallelPlan {
        path: path.to_path_buf(),
        file: Arc::new(file),
        ranges,
        jobs,
    }))
}

pub(super) fn bounded_chunk_count(requested: u64) -> Option<usize> {
    let count = usize::try_from(requested).ok()?;
    let bytes = count
        .checked_add(4)?
        .checked_mul(PLANNED_CHUNK_BYTES)?
        .checked_add(SCAN_BUFFER_BYTES)?;
    (bytes <= PLAN_BYTES).then_some(count)
}

fn leading_bom_len(file: &File) -> std::io::Result<u64> {
    let mut head = [0u8; 3];
    let mut filled = 0;
    while filled < head.len() {
        let n = read_at(file, &mut head[filled..], filled as u64)?;
        if n == 0 {
            break;
        }
        filled += n;
    }
    Ok(if head == [0xEF, 0xBB, 0xBF] { 3 } else { 0 })
}
