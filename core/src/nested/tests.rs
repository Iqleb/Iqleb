use super::flatten::flatten_batch;
use super::json_text::{write_json, Crumb};
use super::*;
use super::{MAX_NESTED_CELL_BYTES, MAX_NESTED_DEPTH};
use crate::IqlebError;
use arrow::array::{Array, ArrayRef, AsArray, RecordBatch};
use arrow::array::{
    BinaryArray, BooleanArray, Date32Array, Float64Array, Int64Array, Int64Builder, ListArray,
    ListBuilder, MapBuilder, StringArray, StringBuilder, StructArray, TimestampMicrosecondArray,
};
use arrow::datatypes::{DataType, Field, Schema};
use serde_json::Value;
use std::path::Path;
use std::sync::Arc;

mod cell_budget;
mod compatibility_fallback;
mod depth_ceiling;
mod direct_rendering;
mod flat_batches;
mod json_shapes;
mod narrow_numeric;
mod support;
mod temporal_text;

pub(super) fn field(name: &str, array: ArrayRef) -> (Arc<Field>, ArrayRef) {
    (
        Arc::new(Field::new(name, array.data_type().clone(), true)),
        array,
    )
}

pub(super) fn one_member(array: ArrayRef) -> ArrayRef {
    Arc::new(StructArray::new(
        vec![Field::new("v", array.data_type().clone(), true)].into(),
        vec![array],
        None,
    ))
}

pub(super) fn fallback_cell(array: ArrayRef) -> String {
    let cells = nested_to_json_string(&array, Path::new("input.arrow"), "payload").unwrap();
    cells.as_string::<i32>().value(0).to_string()
}
