use std::collections::HashMap;
use std::path::Path;

use arrow::datatypes::Schema;

use crate::convert::admission::too_large;
use crate::IqlebError;

const COPIES: usize = 4;
const STAGE: &str = "column metadata";

fn text_bytes(metadata: &HashMap<String, String>) -> usize {
    metadata
        .iter()
        .map(|(key, value)| key.len().saturating_add(value.len()))
        .fold(0, usize::saturating_add)
}

fn held_bytes(schema: &Schema) -> usize {
    schema
        .flattened_fields()
        .into_iter()
        .map(|field| text_bytes(field.metadata()))
        .fold(text_bytes(schema.metadata()), usize::saturating_add)
        .saturating_mul(COPIES)
}

pub(super) fn admit(schema: &Schema, display: &Path, limit: usize) -> Result<(), IqlebError> {
    let bytes = held_bytes(schema);
    if bytes > limit {
        return Err(too_large(display, STAGE, bytes, limit));
    }
    Ok(())
}

#[cfg(test)]
mod tests;
