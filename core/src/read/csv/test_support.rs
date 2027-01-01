use arrow::array::{Array, RecordBatch};
use arrow::datatypes::{DataType, Field, Schema, SchemaRef};
use std::path::Path;
use std::sync::Arc;

use crate::format::CsvOptions;

use super::padding::QuotedPadding;

pub(super) fn no_padding() -> QuotedPadding {
    QuotedPadding::new(Path::new(""), &CsvOptions::default(), b',', 0)
}

pub(super) fn string_schema(columns: usize) -> SchemaRef {
    Arc::new(Schema::new(
        (0..columns)
            .map(|i| Field::new(format!("c{i}"), DataType::Utf8, true))
            .collect::<Vec<_>>(),
    ))
}

pub(super) fn first_column(batches: Vec<RecordBatch>) -> Vec<String> {
    batches
        .iter()
        .flat_map(|batch| {
            let column = batch
                .column(0)
                .as_any()
                .downcast_ref::<arrow::array::StringArray>()
                .unwrap();
            column
                .iter()
                .map(|v| v.unwrap().to_string())
                .collect::<Vec<_>>()
        })
        .collect()
}
