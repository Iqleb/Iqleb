use arrow::array::{Array, ArrayRef, StringBuilder};
use arrow::datatypes::{
    DataType, Date32Type, Date64Type, Float16Type, Float32Type, Float64Type, Int16Type, Int32Type,
    Int64Type, Int8Type, UInt16Type, UInt32Type, UInt64Type, UInt8Type,
};
use arrow::util::display::{ArrayFormatter, FormatOptions};
use std::collections::HashSet;
use std::path::Path;
use std::sync::Arc;

use super::temporal::{
    check_time, render_text_date32, split_instant, temporal_out_of_range, text_year,
    zone_offset_seconds, zoned_raw,
};
use super::{is_nested, MAX_NESTED_CELL_BYTES, MAX_NESTED_DEPTH};
use crate::{Detail, IqlebError, Ours};

const MAX_PREALLOCATED_ITEMS: usize = 1 << 16;
const ESCAPE_SCAN_BYTES: usize = 64;

pub(super) fn rendered_map_key(
    keys: &dyn Array,
    row: usize,
    depth: u32,
    crumb: &Crumb<'_>,
    path: &Path,
) -> Result<String, IqlebError> {
    let mut key = Vec::new();
    write_json(keys, row, depth, crumb, path, &mut key)?;
    if key.starts_with(b"\"") {
        return Ok(serde_json::from_slice(&key).expect("a rendered json string parses"));
    }
    Ok(String::from_utf8(key).expect("rendered json is utf-8"))
}

pub(crate) fn map_key_collision(column: &str, key: String, index: usize) -> IqlebError {
    IqlebError::MapKeyCollision {
        column: column.to_string(),
        key,
        entry: index + 1,
    }
}

fn cell_over_budget(path: &Path, column: &str) -> IqlebError {
    IqlebError::ReadFailed {
        path: path.display().to_string(),
        detail: Detail::ours(Ours::NestedCellTooLarge {
            column: column.to_string(),
            limit: crate::read::guard::human_bytes(MAX_NESTED_CELL_BYTES as u64),
        }),
    }
}

pub(super) struct Crumb<'a> {
    pub(super) name: &'a str,
    pub(super) parent: Option<&'a Crumb<'a>>,
}

impl Crumb<'_> {
    fn column(&self) -> String {
        match self.parent {
            Some(parent) => {
                let mut column = parent.column();
                column.push('.');
                column.push_str(self.name);
                column
            }
            None => self.name.to_string(),
        }
    }

    fn root(&self) -> &str {
        match self.parent {
            Some(parent) => parent.root(),
            None => self.name,
        }
    }
}

pub(crate) fn write_text(value: &str, out: &mut Vec<u8>) {
    let escaped = value
        .as_bytes()
        .chunks(ESCAPE_SCAN_BYTES)
        .any(|chunk| chunk.iter().fold(false, |any, &b| any | needs_escape(b)));
    if escaped {
        serde_json::to_writer(out, value).expect("writing json into a Vec cannot fail");
    } else {
        out.push(b'"');
        out.extend_from_slice(value.as_bytes());
        out.push(b'"');
    }
}

fn needs_escape(byte: u8) -> bool {
    (byte < 0x20) | (byte == b'"') | (byte == b'\\')
}

pub(crate) fn write_float(value: f64, out: &mut Vec<u8>) {
    if value.is_finite() {
        serde_json::to_writer(out, &value).expect("writing json into a Vec cannot fail");
    } else {
        out.extend_from_slice(if value.is_nan() {
            b"\"NaN\""
        } else if value > 0.0 {
            b"\"inf\""
        } else {
            b"\"-inf\""
        });
    }
}

fn write_integer(value: impl std::fmt::Display, out: &mut Vec<u8>) {
    use std::io::Write as _;
    write!(out, "{value}").expect("writing json into a Vec cannot fail");
}

pub(super) fn write_json(
    array: &dyn Array,
    row: usize,
    depth: u32,
    crumb: &Crumb<'_>,
    path: &Path,
    out: &mut Vec<u8>,
) -> Result<(), IqlebError> {
    use arrow::array::*;
    use std::io::Write as _;

    if out.len() > MAX_NESTED_CELL_BYTES {
        return Err(cell_over_budget(path, crumb.root()));
    }
    if array.is_null(row) || (depth >= MAX_NESTED_DEPTH && is_nested(array.data_type())) {
        out.extend_from_slice(b"null");
        return Ok(());
    }
    match array.data_type() {
        DataType::Boolean => {
            let value = array.as_boolean().value(row);
            out.extend_from_slice(if value { b"true" } else { b"false" });
        }
        DataType::Int8 => write_integer(array.as_primitive::<Int8Type>().value(row), out),
        DataType::Int16 => write_integer(array.as_primitive::<Int16Type>().value(row), out),
        DataType::Int32 => write_integer(array.as_primitive::<Int32Type>().value(row), out),
        DataType::Int64 => write_integer(array.as_primitive::<Int64Type>().value(row), out),
        DataType::UInt8 => write_integer(array.as_primitive::<UInt8Type>().value(row), out),
        DataType::UInt16 => write_integer(array.as_primitive::<UInt16Type>().value(row), out),
        DataType::UInt32 => write_integer(array.as_primitive::<UInt32Type>().value(row), out),
        DataType::UInt64 => write_integer(array.as_primitive::<UInt64Type>().value(row), out),
        DataType::Float16 => {
            write_float(array.as_primitive::<Float16Type>().value(row).to_f64(), out)
        }
        DataType::Float32 => write_float(
            f64::from(array.as_primitive::<Float32Type>().value(row)),
            out,
        ),
        DataType::Float64 => write_float(array.as_primitive::<Float64Type>().value(row), out),
        DataType::Utf8 => write_text(array.as_string::<i32>().value(row), out),
        DataType::LargeUtf8 => write_text(array.as_string::<i64>().value(row), out),
        DataType::Utf8View => write_text(array.as_string_view().value(row), out),
        dt if crate::binary::is_binary(dt) => {
            write_text(
                &crate::binary::encoded_value(array, row).expect("non-null binary"),
                out,
            );
        }
        DataType::Date32 => {
            let value = array.as_primitive::<Date32Type>().value(row);
            let rendered = render_text_date32(value, path, &crumb.column())?;
            out.push(b'"');
            write!(out, "{}", rendered.date()).expect("writing json into a Vec cannot fail");
            out.push(b'"');
        }
        DataType::Timestamp(unit, None) => {
            let (value, datatype) = zoned_raw(array, row, unit);
            let (secs, nanos) = split_instant(value, unit);
            let rendered = chrono::DateTime::from_timestamp(secs, nanos)
                .filter(|t| text_year(chrono::Datelike::year(t)))
                .ok_or_else(|| temporal_out_of_range(path, &crumb.column(), datatype, value))?
                .naive_utc();
            out.push(b'"');
            write!(out, "{rendered:?}").expect("writing json into a Vec cannot fail");
            out.push(b'"');
        }
        DataType::Decimal32(_, _)
        | DataType::Decimal64(_, _)
        | DataType::Decimal128(_, _)
        | DataType::Decimal256(_, _) => {
            if let Some(text) = crate::read::decimal_text(&array.slice(row, 1)) {
                out.extend_from_slice(text.as_string::<i32>().value(0).as_bytes());
            } else {
                out.extend_from_slice(displayed(array, row, crumb)?.as_bytes());
            }
        }
        DataType::Time32(_) | DataType::Time64(_) => {
            check_time(array, row, path, &crumb.column())?;
            write_text(&displayed(array, row, crumb)?, out)
        }
        DataType::Date64 => {
            let value = array.as_primitive::<Date64Type>().value(row);
            let column = crumb.column();
            let days = i32::try_from(value.div_euclid(86_400_000))
                .map_err(|_| temporal_out_of_range(path, &column, "Date32", value))?;
            let rendered = render_text_date32(days, path, &column)?;
            out.push(b'"');
            write!(out, "{}", rendered.date()).expect("writing json into a Vec cannot fail");
            out.push(b'"');
        }
        DataType::Timestamp(unit, Some(zone)) => {
            let Ok(zone) = zone.parse::<arrow::array::timezone::Tz>() else {
                write_text(&displayed(array, row, crumb)?, out);
                return Ok(());
            };
            let (value, datatype) = zoned_raw(array, row, unit);
            let column = crumb.column();
            let (secs, nanos) = split_instant(value, unit);
            let utc = chrono::DateTime::from_timestamp(secs, nanos)
                .filter(|t| text_year(chrono::Datelike::year(t)))
                .ok_or_else(|| temporal_out_of_range(path, &column, datatype, value))?;
            let offset = zone_offset_seconds(&zone, utc);
            let local = utc.with_timezone(
                &chrono::FixedOffset::east_opt(offset).expect("zone offsets stay inside a day"),
            );
            let text = if offset % 60 != 0 {
                utc.to_rfc3339_opts(chrono::SecondsFormat::AutoSi, true)
            } else if text_year(chrono::Datelike::year(&local)) {
                local.to_rfc3339_opts(chrono::SecondsFormat::AutoSi, true)
            } else {
                return Err(temporal_out_of_range(path, &column, datatype, value));
            };
            write_text(&text, out)
        }
        dt if dt.is_temporal() => write_text(&displayed(array, row, crumb)?, out),
        DataType::Struct(fields) => {
            let a = array.as_struct();
            out.push(b'{');
            for (index, field) in fields.iter().enumerate() {
                if index > 0 {
                    out.push(b',');
                }
                write_text(field.name(), out);
                out.push(b':');
                let child = Crumb {
                    name: field.name(),
                    parent: Some(crumb),
                };
                write_json(a.column(index).as_ref(), row, depth + 1, &child, path, out)?;
            }
            out.push(b'}');
        }
        DataType::List(_) => {
            let values = array.as_list::<i32>().value(row);
            write_elements(values.as_ref(), depth, crumb, path, out)?;
        }
        DataType::LargeList(_) => {
            let values = array.as_list::<i64>().value(row);
            write_elements(values.as_ref(), depth, crumb, path, out)?;
        }
        DataType::FixedSizeList(_, _) => {
            let values = array.as_fixed_size_list().value(row);
            write_elements(values.as_ref(), depth, crumb, path, out)?;
        }
        DataType::Map(_, _) => {
            let entries = array.as_map().value(row);
            let keys = entries.column(0);
            let values = entries.column(1);
            let column = crumb.column();
            let mut rendered = HashSet::with_capacity(entries.len().min(MAX_PREALLOCATED_ITEMS));
            out.push(b'{');
            for index in 0..entries.len() {
                let key = rendered_map_key(keys.as_ref(), index, depth + 1, crumb, path)?;
                if !rendered.insert(key.clone()) {
                    return Err(map_key_collision(&column, key, index));
                }
                if index > 0 {
                    out.push(b',');
                }
                write_text(&key, out);
                out.push(b':');
                write_json(values.as_ref(), index, depth + 1, crumb, path, out)?;
            }
            out.push(b'}');
        }
        DataType::ListView(_) => {
            let values = array.as_list_view::<i32>().value(row);
            write_elements(values.as_ref(), depth, crumb, path, out)?;
        }
        DataType::LargeListView(_) => {
            let values = array.as_list_view::<i64>().value(row);
            write_elements(values.as_ref(), depth, crumb, path, out)?;
        }
        DataType::Dictionary(_, _) => downcast_dictionary_array!(
            array => write_json(
                array.values().as_ref(),
                array.key(row).expect("a valid dictionary row has a key"),
                depth,
                crumb,
                path,
                out,
            )?,
            _ => unreachable!("the arm matched a dictionary"),
        ),
        DataType::RunEndEncoded(_, _) => downcast_run_array!(
            array => write_json(
                array.values().as_ref(),
                array.get_physical_index(row),
                depth,
                crumb,
                path,
                out,
            )?,
            _ => unreachable!("the arm matched a run-end-encoded array"),
        ),
        DataType::Null => out.extend_from_slice(b"null"),
        dt => {
            return Err(IqlebError::UnsupportedArrowColumn {
                column: crumb.root().to_string(),
                datatype: dt.to_string(),
            })
        }
    }
    Ok(())
}

fn displayed(array: &dyn Array, row: usize, crumb: &Crumb<'_>) -> Result<String, IqlebError> {
    ArrayFormatter::try_new(array, &FormatOptions::new())
        .and_then(|formatter| formatter.value(row).try_to_string())
        .map_err(|e| IqlebError::ValueOutOfRange {
            column: crumb.column(),
            also: Vec::new(),
            rejected: Vec::new(),
            detail: Detail::foreign(e),
        })
}

fn write_elements(
    values: &dyn Array,
    depth: u32,
    crumb: &Crumb<'_>,
    path: &Path,
    out: &mut Vec<u8>,
) -> Result<(), IqlebError> {
    out.push(b'[');
    for index in 0..values.len() {
        if index > 0 {
            out.push(b',');
        }
        write_json(values, index, depth + 1, crumb, path, out)?;
    }
    out.push(b']');
    Ok(())
}

#[cfg(any(test, feature = "fuzzing"))]
pub(crate) fn nested_to_json_string(
    array: &ArrayRef,
    path: &Path,
    column: &str,
) -> Result<ArrayRef, IqlebError> {
    nested_to_json_cells(array, path, column, false)
}

pub(super) struct NestedCells<'a> {
    array: &'a ArrayRef,
    path: &'a Path,
    column: &'a str,
    marked: bool,
    cells: StringBuilder,
    text: Vec<u8>,
}

impl<'a> NestedCells<'a> {
    pub(super) fn new(array: &'a ArrayRef, path: &'a Path, column: &'a str, marked: bool) -> Self {
        Self {
            array,
            path,
            column,
            marked,
            cells: StringBuilder::with_capacity(
                array.len().min(MAX_PREALLOCATED_ITEMS),
                array.len().min(MAX_PREALLOCATED_ITEMS) * 16,
            ),
            text: Vec::new(),
        }
    }

    pub(super) fn push(&mut self, row: usize) -> Result<usize, IqlebError> {
        let crumb = Crumb {
            name: self.column,
            parent: None,
        };
        self.text.clear();
        match write_json(
            self.array.as_ref(),
            row,
            0,
            &crumb,
            self.path,
            &mut self.text,
        ) {
            Err(IqlebError::TemporalOutOfRange { value, .. }) if self.marked => {
                let cell = format!("{value}{}", crate::stats::OUT_OF_RANGE_MARKER);
                self.cells.append_value(&cell);
                return Ok(cell.len());
            }
            written => written?,
        }
        if self.text.len() > MAX_NESTED_CELL_BYTES {
            return Err(cell_over_budget(self.path, self.column));
        }
        if self.text == b"null" {
            self.cells.append_null();
            return Ok(0);
        }
        self.cells
            .append_value(std::str::from_utf8(&self.text).expect("rendered json is utf-8"));
        Ok(self.text.len())
    }

    pub(super) fn finish(mut self) -> ArrayRef {
        Arc::new(self.cells.finish())
    }
}

pub(crate) fn nested_to_json_cells(
    array: &ArrayRef,
    path: &Path,
    column: &str,
    marked: bool,
) -> Result<ArrayRef, IqlebError> {
    let mut cells = NestedCells::new(array, path, column, marked);
    for row in 0..array.len() {
        cells.push(row)?;
    }
    Ok(cells.finish())
}
