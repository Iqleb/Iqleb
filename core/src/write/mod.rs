use arrow::array::{Array, AsArray};
use arrow::datatypes::{DataType, Field, Int64Type, Schema, UInt64Type};
use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use crate::read::BatchSource;

pub(crate) mod arrow_ipc;
pub(crate) mod binary_json;
pub(crate) mod csv;
pub(crate) mod first_failure;
pub(crate) mod geodata;
pub(crate) mod header;
pub(crate) mod json;
pub(crate) mod markdown_table;
pub(crate) mod ods;
pub(crate) mod parquet;
mod schema_text;
pub(crate) mod text;
pub(crate) mod xlsx;
pub(crate) mod xlsx_sheets;
mod xlsx_widths;

pub(crate) fn check_target_columns(
    to: crate::format::OutputFormat,
    columns: usize,
    display: &Path,
) -> Result<(), crate::IqlebError> {
    use crate::format::OutputFormat;
    match to {
        OutputFormat::Json
        | OutputFormat::Jsonl
        | OutputFormat::Msgpack
        | OutputFormat::Bson
        | OutputFormat::Cbor => json::check_column_count(columns),
        OutputFormat::Xlsx => xlsx::check_column_count(columns),
        OutputFormat::Ods => ods::check_column_count(columns, display),
        OutputFormat::Parquet => parquet::check_columns(columns, display),
        _ => Ok(()),
    }
}

pub(crate) fn mark_numbers_as_text(source: &mut BatchSource, columns: &[String]) {
    if columns.is_empty() {
        return;
    }
    let fields: Vec<Field> = source
        .schema
        .fields()
        .iter()
        .map(|field| {
            let field = field.as_ref().clone();
            match columns.contains(field.name()) {
                true => field.with_metadata(HashMap::from([(
                    xlsx::NUMBERS_AS_TEXT_MARK.to_owned(),
                    String::new(),
                )])),
                false => field,
            }
        })
        .collect();
    source.schema = Arc::new(Schema::new(fields));
}

#[derive(Clone, Copy)]
pub(crate) struct Destination<'a> {
    pub(crate) path: &'a Path,
    pub(crate) display: &'a Path,
}

fn integer_at(array: &dyn Array, row: usize) -> i128 {
    match array.data_type() {
        DataType::UInt64 => array.as_primitive::<UInt64Type>().value(row).into(),
        _ => array.as_primitive::<Int64Type>().value(row).into(),
    }
}
