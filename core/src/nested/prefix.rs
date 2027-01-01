use arrow::array::{Array, AsArray};
use arrow::datatypes::DataType;
use serde_json::Value;
use std::collections::HashSet;
use std::path::Path;

use super::json_text::{map_key_collision, rendered_map_key, Crumb};
use super::value::render;
use super::{is_nested, MAX_NESTED_DEPTH};
use crate::IqlebError;

pub(crate) fn nested_value_prefix(
    array: &dyn Array,
    row: usize,
    path: &Path,
    column: &str,
    limit: usize,
) -> Result<Option<String>, IqlebError> {
    let renders_text = matches!(
        array.data_type(),
        DataType::Struct(_)
            | DataType::List(_)
            | DataType::LargeList(_)
            | DataType::FixedSizeList(_, _)
            | DataType::Map(_, _)
    );
    if !renders_text || array.is_null(row) {
        return Ok(None);
    }
    let mut out = String::new();
    write(array, row, 0, path, column, limit, &mut out)?;
    Ok(Some(out))
}

fn write(
    array: &dyn Array,
    row: usize,
    depth: u32,
    path: &Path,
    column: &str,
    limit: usize,
    out: &mut String,
) -> Result<(), IqlebError> {
    if out.len() >= limit {
        return Ok(());
    }
    if array.is_null(row) || (depth >= MAX_NESTED_DEPTH && is_nested(array.data_type())) {
        out.push_str("null");
        return Ok(());
    }
    match array.data_type() {
        DataType::Struct(fields) if distinct(fields.iter().map(|f| f.name().as_str())) => {
            let a = array.as_struct();
            out.push('{');
            for (i, field) in fields.iter().enumerate() {
                if out.len() >= limit {
                    return Ok(());
                }
                if i > 0 {
                    out.push(',');
                }
                out.push_str(&Value::String(field.name().clone()).to_string());
                out.push(':');
                let child = format!("{column}.{}", field.name());
                write(
                    a.column(i).as_ref(),
                    row,
                    depth + 1,
                    path,
                    &child,
                    limit,
                    out,
                )?;
            }
            out.push('}');
        }
        DataType::List(_) => {
            let values = array.as_list::<i32>().value(row);
            elements(values.as_ref(), depth, path, column, limit, out)?;
        }
        DataType::LargeList(_) => {
            let values = array.as_list::<i64>().value(row);
            elements(values.as_ref(), depth, path, column, limit, out)?;
        }
        DataType::FixedSizeList(_, _) => {
            let values = array.as_fixed_size_list().value(row);
            elements(values.as_ref(), depth, path, column, limit, out)?;
        }
        DataType::Map(_, _) => {
            let entries = array.as_map().value(row);
            let keys = entries.column(0);
            let values = entries.column(1);
            let crumb = Crumb {
                name: column,
                parent: None,
            };
            let mut seen = HashSet::new();
            out.push('{');
            for i in 0..entries.len() {
                if out.len() >= limit {
                    return Ok(());
                }
                let key = rendered_map_key(keys.as_ref(), i, depth + 1, &crumb, path)?;
                if !seen.insert(key.clone()) {
                    return Err(map_key_collision(column, key, i));
                }
                if i > 0 {
                    out.push(',');
                }
                out.push_str(&Value::String(key).to_string());
                out.push(':');
                write(values.as_ref(), i, depth + 1, path, column, limit, out)?;
            }
            out.push('}');
        }
        _ => out.push_str(&render(array, row, depth, path, column)?.to_string()),
    }
    Ok(())
}

fn elements(
    values: &dyn Array,
    depth: u32,
    path: &Path,
    column: &str,
    limit: usize,
    out: &mut String,
) -> Result<(), IqlebError> {
    out.push('[');
    for i in 0..values.len() {
        if out.len() >= limit {
            return Ok(());
        }
        if i > 0 {
            out.push(',');
        }
        write(values, i, depth + 1, path, column, limit, out)?;
    }
    out.push(']');
    Ok(())
}

fn distinct<'a>(mut names: impl Iterator<Item = &'a str>) -> bool {
    let mut seen = HashSet::new();
    names.all(|name| seen.insert(name))
}
