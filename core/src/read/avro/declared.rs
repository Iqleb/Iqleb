use std::path::Path;

use super::oversized::{declared_over_budget, MAX_DECLARED_ELEMENTS};
use crate::convert::admission::over_budget;
use crate::convert::resources::process_resources;
use crate::{Detail, IqlebError};

pub(super) fn check(path: &Path) -> Result<(), IqlebError> {
    let limit = process_resources().limits().1;
    let Some((elements, bytes, zero_size)) = declared_over_budget(path, limit as u64 / 2) else {
        return Ok(());
    };
    if elements > MAX_DECLARED_ELEMENTS {
        return Err(IqlebError::NeedsMemory {
            path: path.display().to_string(),
            detail: Detail::avro_refused(format!(
                "its Avro arrays or maps declare {elements} items for one batch of rows, more than Iqleb reads at once"
            )),
        });
    }
    let required = usize::try_from(bytes.saturating_mul(2)).unwrap_or(usize::MAX);
    let stage = if zero_size {
        "Avro arrays and maps of items with no bytes"
    } else {
        "Avro nested arrays and maps of items of one byte"
    };
    Err(over_budget(path, stage, required, limit, required))
}
