use parquet::errors::ParquetError;

use super::pages;
use super::{Destination, ENCODE_MEMORY_BYTES, METADATA_BYTES};
use crate::convert::admission::{over_budget, too_large, MIB};
use crate::convert::resources::FILE_FLOOR;
use crate::detail::{Ours, RaisedMetadataLimit};
use crate::IqlebError;

pub(super) fn refusal(
    display: &std::path::Path,
    budget: usize,
    stage: &str,
    bytes: usize,
    limit: usize,
) -> IqlebError {
    if budget < ENCODE_MEMORY_BYTES {
        over_budget(display, stage, bytes, limit, FILE_FLOOR)
    } else {
        too_large(display, stage, bytes, limit)
    }
}

pub(super) fn metadata_refusal(
    display: &std::path::Path,
    budget: usize,
    columns: usize,
    row_groups: usize,
    required: usize,
    limit: usize,
) -> IqlebError {
    let chunks = columns.saturating_mul(row_groups) as u128;
    let required = required.max(1) as u128;
    let chunks_within = |bytes: usize| (chunks * bytes as u128 / required) as u64;
    let max_chunks = chunks_within(METADATA_BYTES);
    let limit_chunks = chunks_within(limit);
    IqlebError::NeedsMemory {
        path: display.display().to_string(),
        detail: crate::detail::Detail::ours(Ours::ParquetMetadataLimit {
            columns: columns as u64,
            row_groups: row_groups as u64,
            chunks: chunks as u64,
            limit_chunks,
            raised: (budget < ENCODE_MEMORY_BYTES && max_chunks > limit_chunks).then_some(
                RaisedMetadataLimit {
                    suggest_mib: (FILE_FLOOR / MIB) as u64,
                    max_chunks,
                },
            ),
        }),
    }
}

pub(super) fn workers_terminated(dest: Destination<'_>) -> IqlebError {
    IqlebError::write_ours(dest.display, Ours::ParquetEncodeWorkersTerminated)
}

pub(super) fn encode_failure(
    dest: Destination<'_>,
    budget: usize,
    columns: usize,
    row_groups: usize,
    error: ParquetError,
) -> IqlebError {
    match error {
        ParquetError::External(inner) => match inner.downcast::<pages::MetadataLimit>() {
            Ok(limit) => metadata_refusal(
                dest.display,
                budget,
                columns,
                row_groups,
                limit.required,
                limit.limit,
            ),
            Err(inner) => match inner.downcast::<pages::OwnSentence>() {
                Ok(own) => IqlebError::write_output_refused(
                    dest.display,
                    &format!("Parquet error: {}", own.0),
                ),
                Err(inner) => IqlebError::write_error(dest.display, ParquetError::External(inner)),
            },
        },
        error => IqlebError::write_error(dest.display, error),
    }
}
