use std::path::Path;

use super::schema_depth::SchemaShape;
use crate::read::dimensions::group_digits;
use crate::read::guard::{charged_repeat, Budget};
use crate::read::BATCH_SIZE;
use crate::IqlebError;

pub(super) const LEAF_BYTES: u64 = 38 * 1024;
pub(super) const EMPTY_LEAF_BYTES: u64 = 3584;
pub(super) const GROUP_BYTES: u64 = 5 * 1024;
pub(super) const EMPTY_GROUP_BYTES: u64 = 2 * 1024;
pub(super) const NAME_BYTES: u64 = 10;
pub(super) const CHUNK_BYTES: u64 = 1024;
pub(super) const BATCH_VALUE_BYTES: u64 = 24;

pub(super) fn charge_columns(path: &Path, shape: &SchemaShape) -> Result<(), IqlebError> {
    let (leaf_bytes, group_bytes) = if shape.rows > 0 {
        (LEAF_BYTES, GROUP_BYTES)
    } else {
        (EMPTY_LEAF_BYTES, EMPTY_GROUP_BYTES)
    };
    let budget = Budget::for_conversion(path);
    let stage = format!("{} Parquet columns", group_digits(shape.leaves));
    let _leaves = charged_repeat(&budget, &stage, leaf_bytes, shape.leaves)?;
    let _groups = charged_repeat(&budget, &stage, group_bytes, shape.groups)?;
    let _names = charged_repeat(&budget, &stage, NAME_BYTES, shape.name_bytes)?;
    let chunks = shape
        .leaves
        .saturating_mul(shape.row_groups.saturating_sub(1));
    let chunk_stage = format!(
        "{} Parquet columns in {} row groups",
        group_digits(shape.leaves),
        group_digits(shape.row_groups)
    );
    let _chunks = charged_repeat(&budget, &chunk_stage, CHUNK_BYTES, chunks)?;
    let batch_rows = u64::try_from(shape.rows)
        .unwrap_or(0)
        .min(BATCH_SIZE as u64)
        .saturating_sub(1);
    let batch_stage = format!("{} Parquet columns of a batch", group_digits(shape.leaves));
    let _batch = charged_repeat(
        &budget,
        &batch_stage,
        BATCH_VALUE_BYTES.saturating_mul(batch_rows),
        shape.leaves,
    )?;
    Ok(())
}
