use arrow::array::Array;
use serde_json::Value;
use std::path::Path;

pub(crate) const OUT_OF_RANGE_MARKER: &str = " (out of range)";

pub(crate) fn marked_cell_string(
    array: &dyn Array,
    row: usize,
    path: &Path,
    column: &str,
) -> Result<Option<String>, crate::IqlebError> {
    match cell_string(array, row, path, column) {
        Err(crate::IqlebError::TemporalOutOfRange { value, .. }) => {
            Ok(Some(format!("{value}{OUT_OF_RANGE_MARKER}")))
        }
        other => other,
    }
}

pub(crate) fn cell_string(
    array: &dyn Array,
    row: usize,
    path: &Path,
    column: &str,
) -> Result<Option<String>, crate::IqlebError> {
    let prefix_bytes = 4 * (crate::inspect::SAMPLE_CELL_MAX_CHARS + 1);
    if let Some(text) = crate::nested::nested_value_prefix(array, row, path, column, prefix_bytes)?
    {
        return Ok(Some(text));
    }
    Ok(
        match crate::nested::array_value_to_json(array, row, path, column)? {
            Value::Null => None,
            Value::String(s) => Some(s),
            Value::Number(n) if n.is_f64() => Some(n.to_string().replace("e+", "e")),
            other => Some(other.to_string()),
        },
    )
}
