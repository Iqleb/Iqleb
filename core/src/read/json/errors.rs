use arrow::datatypes::Fields;
use std::path::Path;

use super::tree::{Json, Record};
use super::{MAX_JSON_RECORD_BYTES, MAX_JSON_SCHEMA_BYTES, MAX_JSON_SCHEMA_FIELDS};
use crate::{Detail, IqlebError, Ours, Position, ValueType};

pub(crate) fn find_late_key(record: &Record, fields: &Fields) -> Option<String> {
    record
        .iter()
        .map(|(key, _)| key)
        .find(|key| fields.find(key.as_str()).is_none())
        .cloned()
}

pub(crate) fn late_key_error(key: &str, at: Option<Position>) -> IqlebError {
    let column = key.split('.').next().unwrap_or(key).to_string();
    IqlebError::ValueOutOfRange {
        column,
        also: Vec::new(),
        rejected: Vec::new(),
        detail: Detail::ours(Ours::JsonLateKey {
            key: key.to_string(),
            at,
        }),
    }
}

// arrow-json's strict-mode message for a late key: "column 'x' missing from schema", or, for a
// nested one, "whilst decoding field '<parent>': column 'x' missing from schema". Returns the
// dotted path ("x" or "<parent>.x") so callers never need to know which shape they got.
pub(crate) fn late_key_from_arrow_message(message: &str) -> Option<String> {
    let quoted = |rest: &str| -> Option<String> {
        let text: String = rest.chars().take_while(|&c| c != '\'').collect();
        (!text.is_empty()).then_some(text)
    };
    let key = quoted(message.split("column '").nth(1)?)?;
    match message.split("field '").nth(1).and_then(quoted) {
        Some(parent) => Some(format!("{parent}.{key}")),
        None => Some(key),
    }
}

pub(super) fn invalid_json(path: &Path, detail: Detail) -> IqlebError {
    IqlebError::InvalidData {
        path: path.display().to_string(),
        expected: Detail::name("JSON"),
        detail,
    }
}

pub(super) fn type_error(
    column: &str,
    value: &Json,
    expected: ValueType,
    at: Position,
) -> IqlebError {
    let mut shown = value.text_form();
    if shown.chars().count() > 40 {
        shown = shown.chars().take(40).collect::<String>() + "…";
    }
    IqlebError::ValueOutOfRange {
        column: column.to_string(),
        also: Vec::new(),
        rejected: Vec::new(),
        detail: Detail::ours(Ours::JsonValueWrongType {
            wanted: expected,
            found: shown,
            at,
        }),
    }
}

pub(super) fn too_many_fields(path: &Path, at: Position) -> IqlebError {
    let limit = MAX_JSON_SCHEMA_FIELDS;
    invalid_json(path, Detail::ours(Ours::JsonTooManyFields { limit, at }))
}

pub(super) fn schema_too_large(path: &Path, at: Position) -> IqlebError {
    let limit = super::guard::human_bytes(MAX_JSON_SCHEMA_BYTES as u64);
    invalid_json(path, Detail::ours(Ours::JsonSchemaTooLarge { limit, at }))
}

pub(crate) fn record_too_large(path: &Path, at: Position) -> IqlebError {
    IqlebError::InvalidData {
        path: path.display().to_string(),
        expected: Detail::name(match at {
            Position::Record(_) => "JSON",
            Position::Line(_) => "JSONL",
        }),
        detail: Detail::ours(Ours::JsonRecordTooLarge {
            limit: super::guard::human_bytes(MAX_JSON_RECORD_BYTES as u64),
            at,
        }),
    }
}
