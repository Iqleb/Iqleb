use arrow::array::{
    ArrayRef, BinaryBuilder, Float64Array, Float64Builder, Int64Builder, StringBuilder,
};
use arrow::util::display::array_value_to_string;
use rusqlite::types::ValueRef;
use std::sync::Arc;

use super::probe::ClassMask;
use crate::types::UiType;
use crate::{Detail, IqlebError, Ours, ValueType};

pub(super) const COLUMN_BYTES: u64 = 256;
const NUMBER_BYTES: u64 = 16;
const TEXT_BYTES: u64 = 48;

pub(super) enum ColumnBuilder {
    Int(Int64Builder),
    Float(Float64Builder),
    Text {
        values: StringBuilder,
        tagged_blobs: bool,
    },
    Binary(BinaryBuilder),
}

impl ColumnBuilder {
    pub(super) fn new(mask: ClassMask) -> Self {
        match mask.kind().to_ui() {
            UiType::Integer => ColumnBuilder::Int(Int64Builder::with_capacity(0)),
            UiType::Float => ColumnBuilder::Float(Float64Builder::with_capacity(0)),
            UiType::Binary => ColumnBuilder::Binary(BinaryBuilder::with_capacity(0, 0)),
            _ => ColumnBuilder::Text {
                values: StringBuilder::with_capacity(0, 0),
                tagged_blobs: mask.blob_is_mixed(),
            },
        }
    }

    pub(super) fn cost(&self, value: ValueRef<'_>) -> u64 {
        let len = match value {
            ValueRef::Text(cell) | ValueRef::Blob(cell) => cell.len() as u64,
            _ => 0,
        };
        match (self, value) {
            (ColumnBuilder::Int(_) | ColumnBuilder::Float(_), _) => NUMBER_BYTES,
            (ColumnBuilder::Text { .. }, ValueRef::Blob(_)) => TEXT_BYTES + len * 4,
            (ColumnBuilder::Text { .. }, _) => TEXT_BYTES + len * 3,
            (ColumnBuilder::Binary(_), _) => TEXT_BYTES + len * 2,
        }
    }

    pub(super) fn append(&mut self, value: ValueRef<'_>, column: &str) -> Result<(), IqlebError> {
        if matches!(value, ValueRef::Null) {
            match self {
                ColumnBuilder::Int(b) => b.append_null(),
                ColumnBuilder::Float(b) => b.append_null(),
                ColumnBuilder::Text { values, .. } => values.append_null(),
                ColumnBuilder::Binary(b) => b.append_null(),
            }
            return Ok(());
        }
        match (self, value) {
            (ColumnBuilder::Int(b), ValueRef::Integer(i)) => b.append_value(i),
            (ColumnBuilder::Float(b), ValueRef::Integer(i)) => b.append_value(i as f64),
            (ColumnBuilder::Float(b), ValueRef::Real(f)) => b.append_value(f),
            (
                ColumnBuilder::Text {
                    values,
                    tagged_blobs,
                },
                value,
            ) => values.append_value(render_text(value, *tagged_blobs, column)?),
            (ColumnBuilder::Binary(b), ValueRef::Blob(bytes)) => b.append_value(bytes),
            (_, value) => {
                return Err(IqlebError::ValueOutOfRange {
                    column: column.to_string(),
                    also: Vec::new(),
                    rejected: Vec::new(),
                    detail: Detail::ours(Ours::SqliteUnexpectedClass {
                        class: class_type(value),
                    }),
                })
            }
        }
        Ok(())
    }

    pub(super) fn finish(self) -> ArrayRef {
        match self {
            ColumnBuilder::Int(mut b) => Arc::new(b.finish()),
            ColumnBuilder::Float(mut b) => Arc::new(b.finish()),
            ColumnBuilder::Text { mut values, .. } => Arc::new(values.finish()),
            ColumnBuilder::Binary(mut b) => Arc::new(b.finish()),
        }
    }
}

fn render_text(
    value: ValueRef<'_>,
    tagged_blobs: bool,
    column: &str,
) -> Result<String, IqlebError> {
    Ok(match value {
        ValueRef::Null => String::new(),
        ValueRef::Integer(i) => i.to_string(),
        ValueRef::Real(f) => array_value_to_string(&Float64Array::from(vec![f]), 0)
            .expect("formatting a float cannot fail"),
        ValueRef::Text(bytes) => {
            let text = std::str::from_utf8(bytes).map_err(|e| {
                let offset = e.valid_up_to();
                IqlebError::ValueOutOfRange {
                    column: column.to_string(),
                    also: Vec::new(),
                    rejected: Vec::new(),
                    detail: Detail::ours(Ours::SqliteTextNotUtf8 {
                        table: String::new(),
                        rowid: None,
                        row: 0,
                        offset,
                        byte: bytes[offset],
                    }),
                }
            })?;
            if tagged_blobs {
                crate::binary::escape_mixed_text(text)
            } else {
                text.to_string()
            }
        }
        ValueRef::Blob(bytes) if tagged_blobs => crate::binary::encode(bytes),
        other => {
            return Err(IqlebError::ValueOutOfRange {
                column: column.to_string(),
                also: Vec::new(),
                rejected: Vec::new(),
                detail: Detail::ours(Ours::SqliteUnexpectedClass {
                    class: class_type(other),
                }),
            })
        }
    })
}

fn class_type(value: ValueRef<'_>) -> ValueType {
    match value {
        ValueRef::Null => ValueType::SqliteNull,
        ValueRef::Integer(_) => ValueType::SqliteInteger,
        ValueRef::Real(_) => ValueType::SqliteReal,
        ValueRef::Text(_) => ValueType::SqliteText,
        ValueRef::Blob(_) => ValueType::SqliteBlob,
    }
}
