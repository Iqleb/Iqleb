use arrow::array::ArrayRef;
use std::path::Path;

use crate::convert::admission::{MAX_BATCH_BYTES, MIB};
use crate::convert::resources::memory_share;
use crate::read::guard::view_expansion_excess;
use crate::{Detail, IqlebError};

const EXPANSION_CEILING: usize = 1024 * MIB;
const EXPANSION_SHARE_DIVISOR: usize = 8;

pub(super) fn expansion_limit() -> usize {
    limit_for(memory_share())
}

pub(super) fn limit_for(share: usize) -> usize {
    (share / EXPANSION_SHARE_DIVISOR).clamp(MAX_BATCH_BYTES, EXPANSION_CEILING)
}

pub(super) fn check_expansion(
    path: &Path,
    columns: &[(&str, &ArrayRef)],
    limit: usize,
) -> Result<(), IqlebError> {
    match view_expansion_excess(columns, limit) {
        Some((name, total)) => Err(over_expansion(path, name, total, limit)),
        None => Ok(()),
    }
}

fn over_expansion(path: &Path, column: &str, bytes: u128, limit: usize) -> IqlebError {
    let bytes = u64::try_from(bytes).unwrap_or(u64::MAX);
    IqlebError::NeedsMemory {
        path: path.display().to_string(),
        detail: Detail::batch_over_budget(format!(
            "the list view columns of a batch, the largest of them '{column}', expand to {} MiB together when their slots are read as lists, above the {} MiB that can be held at once; re-save the column as a list, or raise IQLEB_MEMORY_BUDGET_MB",
            bytes.div_ceil(MIB as u64),
            limit / MIB,
        )),
    }
}
