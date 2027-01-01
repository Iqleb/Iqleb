use arrow::array::{Array, ArrayRef, AsArray};
use arrow::datatypes::{
    DataType, Date32Type, Float16Type, Float32Type, Float64Type, Int16Type, Int32Type, Int64Type,
    Int8Type, TimeUnit, TimestampMicrosecondType, UInt16Type, UInt32Type, UInt64Type, UInt8Type,
};
use serde_json::{Map, Number, Value};
use std::path::Path;

use super::json_text::{map_key_collision, rendered_map_key, Crumb};
use super::temporal::{render_text_date32, render_text_timestamp_us};
use super::{is_nested, MAX_NESTED_DEPTH};
use crate::IqlebError;

const MAX_PREALLOCATED_FIELDS: usize = 1 << 16;

pub(crate) fn array_value_to_json(
    array: &dyn Array,
    row: usize,
    path: &Path,
    column: &str,
) -> Result<Value, IqlebError> {
    render(array, row, 0, path, column)
}

pub(super) fn render(
    array: &dyn Array,
    row: usize,
    depth: u32,
    path: &Path,
    column: &str,
) -> Result<Value, IqlebError> {
    if array.is_null(row) || (depth >= MAX_NESTED_DEPTH && is_nested(array.data_type())) {
        return Ok(Value::Null);
    }
    let value = match array.data_type() {
        DataType::Boolean => Value::Bool(array.as_boolean().value(row)),
        DataType::Int8 => array.as_primitive::<Int8Type>().value(row).into(),
        DataType::Int16 => array.as_primitive::<Int16Type>().value(row).into(),
        DataType::Int32 => array.as_primitive::<Int32Type>().value(row).into(),
        DataType::Int64 => array.as_primitive::<Int64Type>().value(row).into(),
        DataType::UInt8 => array.as_primitive::<UInt8Type>().value(row).into(),
        DataType::UInt16 => array.as_primitive::<UInt16Type>().value(row).into(),
        DataType::UInt32 => array.as_primitive::<UInt32Type>().value(row).into(),
        DataType::UInt64 => array.as_primitive::<UInt64Type>().value(row).into(),
        DataType::Float16 => float_to_json(array.as_primitive::<Float16Type>().value(row).to_f64()),
        DataType::Float32 => {
            float_to_json(f64::from(array.as_primitive::<Float32Type>().value(row)))
        }
        DataType::Float64 => float_to_json(array.as_primitive::<Float64Type>().value(row)),
        DataType::Utf8 => array.as_string::<i32>().value(row).into(),
        DataType::LargeUtf8 => array.as_string::<i64>().value(row).into(),
        DataType::Utf8View => array.as_string_view().value(row).into(),
        dt if crate::binary::is_binary(dt) => {
            Value::String(crate::binary::encoded_value(array, row).expect("non-null binary"))
        }
        DataType::Date32 => {
            let days = array.as_primitive::<Date32Type>().value(row);
            Value::String(render_text_date32(days, path, column)?.date().to_string())
        }
        DataType::Timestamp(TimeUnit::Microsecond, None) => {
            let instant = array.as_primitive::<TimestampMicrosecondType>().value(row);
            Value::String(format!(
                "{:?}",
                render_text_timestamp_us(instant, path, column)?
            ))
        }
        DataType::Struct(fields) => {
            let a = array.as_struct();
            let mut object = Map::with_capacity(fields.len().min(MAX_PREALLOCATED_FIELDS));
            for (i, field) in fields.iter().enumerate() {
                let child = format!("{column}.{}", field.name());
                object.insert(
                    field.name().clone(),
                    render(a.column(i).as_ref(), row, depth + 1, path, &child)?,
                );
            }
            Value::Object(object)
        }
        DataType::List(_) => {
            render_elements(&array.as_list::<i32>().value(row), depth, path, column)?
        }
        DataType::LargeList(_) => {
            render_elements(&array.as_list::<i64>().value(row), depth, path, column)?
        }
        DataType::FixedSizeList(_, _) => {
            render_elements(&array.as_fixed_size_list().value(row), depth, path, column)?
        }

        DataType::Map(_, _) => {
            let entries = array.as_map().value(row);
            let keys = entries.column(0);
            let values = entries.column(1);
            let crumb = Crumb {
                name: column,
                parent: None,
            };
            let mut object = Map::with_capacity(entries.len().min(MAX_PREALLOCATED_FIELDS));
            for i in 0..entries.len() {
                let key = rendered_map_key(keys.as_ref(), i, depth + 1, &crumb, path)?;
                if object.contains_key(&key) {
                    return Err(map_key_collision(column, key, i));
                }
                object.insert(key, render(values.as_ref(), i, depth + 1, path, column)?);
            }
            Value::Object(object)
        }

        _ => Value::Null,
    };
    Ok(value)
}

fn render_elements(
    values: &ArrayRef,
    depth: u32,
    path: &Path,
    column: &str,
) -> Result<Value, IqlebError> {
    (0..values.len())
        .map(|i| render(values.as_ref(), i, depth + 1, path, column))
        .collect::<Result<Vec<_>, _>>()
        .map(Value::Array)
}

fn float_to_json(f: f64) -> Value {
    match Number::from_f64(f) {
        Some(n) => Value::Number(n),
        None => {
            let s = if f.is_nan() {
                "NaN"
            } else if f > 0.0 {
                "inf"
            } else {
                "-inf"
            };
            Value::String(s.to_string())
        }
    }
}
