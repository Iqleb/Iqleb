use super::error::FontError;
use crate::read::dimensions::group_digits;
use crate::read::guard::human_bytes;

pub const MAX_TABLES: usize = 512;
pub const MAX_TABLE_BYTES: u64 = 128 << 20;
pub const MAX_TOTAL_BYTES: u64 = 256 << 20;
pub const MAX_BLOCK_BYTES: u64 = 16 << 20;
pub const MAX_GLYPHS: usize = 65_535;
pub const WORKING_COPIES: u64 = 4;

pub(super) fn check_table_count(count: usize) -> Result<(), FontError> {
    if count == 0 {
        return Err(FontError::damaged("it has no tables"));
    }
    if count > MAX_TABLES {
        return Err(FontError::refused(
            "font-table-count",
            format!(
                "The font declares {} tables, above the {} Iqleb accepts.",
                group_digits(count as u64),
                group_digits(MAX_TABLES as u64)
            ),
        ));
    }
    Ok(())
}

pub(super) fn check_table_bytes(tag: &str, bytes: u64) -> Result<(), FontError> {
    if bytes > MAX_TABLE_BYTES {
        return Err(FontError::refused(
            "font-table-bytes",
            format!(
                "The '{tag}' table declares {}, above the {} Iqleb accepts for one table.",
                human_bytes(bytes),
                human_bytes(MAX_TABLE_BYTES)
            ),
        ));
    }
    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FontLimits {
    pub total_bytes: u64,
}

impl Default for FontLimits {
    fn default() -> Self {
        Self {
            total_bytes: MAX_TOTAL_BYTES,
        }
    }
}

impl FontLimits {
    pub fn for_budget(budget: usize) -> Self {
        Self {
            total_bytes: MAX_TOTAL_BYTES.min(budget as u64 / WORKING_COPIES),
        }
    }

    pub fn check_total(&self, bytes: u64) -> Result<(), FontError> {
        if bytes > self.total_bytes {
            return Err(FontError::refused(
                "font-total-bytes",
                format!(
                    "The font declares {} of table data, above the {} Iqleb accepts.",
                    human_bytes(bytes),
                    human_bytes(self.total_bytes)
                ),
            ));
        }
        Ok(())
    }
}

pub(super) fn check_block_bytes(what: &str, bytes: u64) -> Result<(), FontError> {
    if bytes > MAX_BLOCK_BYTES {
        return Err(FontError::refused(
            "font-block-bytes",
            format!(
                "The {what} declares {}, above the {} Iqleb accepts.",
                human_bytes(bytes),
                human_bytes(MAX_BLOCK_BYTES)
            ),
        ));
    }
    Ok(())
}
