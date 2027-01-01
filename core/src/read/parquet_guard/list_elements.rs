use std::path::Path;

use super::page_header::PageHeaderLite;
use super::pages::over_budget;
use crate::IqlebError;

pub(super) const NESTED_ELEMENT_BYTES: u64 = 80;

pub(super) fn nested_element_bytes(header: &PageHeaderLite, max_repetition: i16) -> u64 {
    if max_repetition < 2 {
        return 0;
    }
    header
        .num_values
        .map_or(0, |values| u64::from(values.max(0) as u32))
        .saturating_mul(NESTED_ELEMENT_BYTES)
}

pub(super) fn check_nested_elements(
    path: &Path,
    header: &PageHeaderLite,
    max_repetition: i16,
    budget: u64,
) -> Result<(), IqlebError> {
    let bytes = nested_element_bytes(header, max_repetition);
    if bytes <= budget {
        return Ok(());
    }
    Err(over_budget(path, "Parquet page", bytes, budget))
}
