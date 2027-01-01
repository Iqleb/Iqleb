use arrow::array::{
    Array, ArrayAccessor, AsArray, BooleanArray, FixedSizeListArray, GenericListArray, MapArray,
    OffsetSizeTrait, PrimitiveArray, RecordBatch, StringArray,
};
use arrow::buffer::NullBuffer;
use arrow::datatypes::{
    ArrowPrimitiveType, DataType, Date32Type, Fields, Float16Type, Float32Type, Float64Type,
    Int16Type, Int32Type, Int64Type, Int8Type, TimeUnit, TimestampMicrosecondType, UInt16Type,
    UInt32Type, UInt64Type, UInt8Type,
};
use chrono::{Datelike, NaiveDateTime, Timelike};
use serde::Serialize;
use std::collections::HashSet;
use std::ops::Range;
use std::path::Path;
use std::sync::Arc;

use crate::nested::{
    is_nested, map_key_collision, render_text_date32, render_text_timestamp_us, write_float,
    write_text, MAX_NESTED_DEPTH,
};
use crate::IqlebError;

const SCALAR_BYTES: usize = 32;
const ESCAPED_BYTE: usize = 6;
const MAX_PREALLOCATED_KEYS: usize = 1 << 16;

pub(super) trait Cells: Sync {
    fn write(&self, row: usize, out: &mut Vec<u8>) -> Result<(), IqlebError>;

    fn largest(&self, _rows: Range<usize>) -> usize {
        SCALAR_BYTES
    }

    fn at_most(&self, _row: usize) -> usize {
        SCALAR_BYTES
    }
}

type Column<'a> = Box<dyn Cells + 'a>;

struct ColumnPath<'a> {
    name: &'a str,
    parent: Option<Arc<ColumnPath<'a>>>,
}

impl ColumnPath<'_> {
    fn text(&self) -> String {
        match &self.parent {
            Some(parent) => format!("{}.{}", parent.text(), self.name),
            None => self.name.to_string(),
        }
    }
}

struct AlwaysNull;

struct Booleans<'a>(&'a BooleanArray);

struct Integers<'a, T: ArrowPrimitiveType>(&'a PrimitiveArray<T>);

struct Floats<'a, T: ArrowPrimitiveType>(&'a PrimitiveArray<T>, fn(T::Native) -> f64);

struct Texts<A>(A);

struct Binaries<A>(A);

struct Dates<'a> {
    array: &'a PrimitiveArray<Date32Type>,
    path: &'a Path,
    column: Arc<ColumnPath<'a>>,
}

struct Timestamps<'a> {
    array: &'a PrimitiveArray<TimestampMicrosecondType>,
    path: &'a Path,
    column: Arc<ColumnPath<'a>>,
}

struct Lists<'a, O: OffsetSizeTrait> {
    array: &'a GenericListArray<O>,
    items: Column<'a>,
}

struct FixedLists<'a> {
    array: &'a FixedSizeListArray,
    items: Column<'a>,
}

struct Maps<'a> {
    array: &'a MapArray,
    keys: &'a StringArray,
    values: Column<'a>,
    column: Arc<ColumnPath<'a>>,
}

pub(super) struct Objects<'a> {
    nulls: Option<&'a NullBuffer>,
    members: Vec<(Vec<u8>, Column<'a>)>,
}

fn write_null(out: &mut Vec<u8>) -> Result<(), IqlebError> {
    out.extend_from_slice(b"null");
    Ok(())
}

impl Cells for AlwaysNull {
    fn write(&self, _: usize, out: &mut Vec<u8>) -> Result<(), IqlebError> {
        write_null(out)
    }
}

impl Cells for Booleans<'_> {
    fn write(&self, row: usize, out: &mut Vec<u8>) -> Result<(), IqlebError> {
        if self.0.is_null(row) {
            return write_null(out);
        }
        out.extend_from_slice(if self.0.value(row) { b"true" } else { b"false" });
        Ok(())
    }
}

impl<T: ArrowPrimitiveType> Cells for Integers<'_, T>
where
    T::Native: Serialize,
{
    fn write(&self, row: usize, out: &mut Vec<u8>) -> Result<(), IqlebError> {
        if self.0.is_null(row) {
            return write_null(out);
        }
        serde_json::to_writer(out, &self.0.value(row))
            .expect("writing json into a Vec cannot fail");
        Ok(())
    }
}

impl<T: ArrowPrimitiveType> Cells for Floats<'_, T> {
    fn write(&self, row: usize, out: &mut Vec<u8>) -> Result<(), IqlebError> {
        if self.0.is_null(row) {
            return write_null(out);
        }
        write_float((self.1)(self.0.value(row)), out);
        Ok(())
    }
}

impl<'a, A: ArrayAccessor<Item = &'a str>> Cells for Texts<A> {
    fn write(&self, row: usize, out: &mut Vec<u8>) -> Result<(), IqlebError> {
        if self.0.is_null(row) {
            return write_null(out);
        }
        write_text(self.0.value(row), out);
        Ok(())
    }

    fn largest(&self, rows: Range<usize>) -> usize {
        ESCAPED_BYTE * longest(&self.0, rows, |row| self.0.value(row).len()) + 4
    }

    fn at_most(&self, row: usize) -> usize {
        if self.0.is_null(row) {
            return 4;
        }
        ESCAPED_BYTE * self.0.value(row).len() + 4
    }
}

impl<'a, A: ArrayAccessor<Item = &'a [u8]>> Cells for Binaries<A> {
    fn write(&self, row: usize, out: &mut Vec<u8>) -> Result<(), IqlebError> {
        if self.0.is_null(row) {
            return write_null(out);
        }
        write_text(&crate::binary::encode(self.0.value(row)), out);
        Ok(())
    }

    fn largest(&self, rows: Range<usize>) -> usize {
        2 * longest(&self.0, rows, |row| self.0.value(row).len()) + SCALAR_BYTES
    }

    fn at_most(&self, row: usize) -> usize {
        if self.0.is_null(row) {
            return SCALAR_BYTES;
        }
        2 * self.0.value(row).len() + SCALAR_BYTES
    }
}

fn longest(array: &dyn Array, rows: Range<usize>, length: impl Fn(usize) -> usize) -> usize {
    rows.filter(|&row| array.is_valid(row))
        .map(length)
        .max()
        .unwrap_or(0)
}

impl Cells for Dates<'_> {
    fn write(&self, row: usize, out: &mut Vec<u8>) -> Result<(), IqlebError> {
        if self.array.is_null(row) {
            return write_null(out);
        }
        let value = self.array.value(row);
        let at = render_text_date32(value, self.path, "")
            .or_else(|_| render_text_date32(value, self.path, &self.column.text()))?;
        let mut text = *b"\"0000-00-00\"";
        put_date(&mut text[1..11], at);
        out.extend_from_slice(&text);
        Ok(())
    }
}

impl Cells for Timestamps<'_> {
    fn write(&self, row: usize, out: &mut Vec<u8>) -> Result<(), IqlebError> {
        if self.array.is_null(row) {
            return write_null(out);
        }
        let value = self.array.value(row);
        let at = render_text_timestamp_us(value, self.path, "")
            .or_else(|_| render_text_timestamp_us(value, self.path, &self.column.text()))?;
        let mut text = *b"\"0000-00-00T00:00:00.000000";
        put_date(&mut text[1..11], at);
        put_digits(&mut text[12..14], at.hour());
        put_digits(&mut text[15..17], at.minute());
        put_digits(&mut text[18..20], at.second());
        let micros = at.nanosecond() / 1_000;
        put_digits(&mut text[21..27], micros);
        let end = match micros {
            0 => 20,
            _ if micros % 1_000 == 0 => 24,
            _ => 27,
        };
        out.extend_from_slice(&text[..end]);
        out.push(b'"');
        Ok(())
    }
}

fn put_date(text: &mut [u8], at: NaiveDateTime) {
    put_digits(&mut text[0..4], at.year().unsigned_abs());
    put_digits(&mut text[5..7], at.month());
    put_digits(&mut text[8..10], at.day());
}

fn put_digits(text: &mut [u8], mut value: u32) {
    for digit in text.iter_mut().rev() {
        *digit = b'0' + (value % 10) as u8;
        value /= 10;
    }
}

fn write_items(
    items: &dyn Cells,
    range: Range<usize>,
    out: &mut Vec<u8>,
) -> Result<(), IqlebError> {
    out.push(b'[');
    for (index, item) in range.enumerate() {
        if index > 0 {
            out.push(b',');
        }
        items.write(item, out)?;
    }
    out.push(b']');
    Ok(())
}

fn largest_items(count: usize, item: usize) -> usize {
    item.saturating_add(1)
        .saturating_mul(count)
        .saturating_add(8)
}

fn items_at_most(items: &dyn Cells, range: Range<usize>) -> usize {
    range.fold(4, |sum: usize, item| {
        sum.saturating_add(1).saturating_add(items.at_most(item))
    })
}

impl<O: OffsetSizeTrait> Lists<'_, O> {
    fn items_of(&self, rows: Range<usize>) -> Range<usize> {
        let offsets = self.array.value_offsets();
        offsets[rows.start].as_usize()..offsets[rows.end].as_usize()
    }
}

impl FixedLists<'_> {
    fn items_of(&self, rows: Range<usize>) -> Range<usize> {
        let count = self.array.value_length() as usize;
        rows.start * count..rows.end * count
    }
}

impl Maps<'_> {
    fn entries_of(&self, rows: Range<usize>) -> Range<usize> {
        let offsets = self.array.value_offsets();
        offsets[rows.start] as usize..offsets[rows.end] as usize
    }
}

impl<O: OffsetSizeTrait> Cells for Lists<'_, O> {
    fn write(&self, row: usize, out: &mut Vec<u8>) -> Result<(), IqlebError> {
        if self.array.is_null(row) {
            return write_null(out);
        }
        write_items(self.items.as_ref(), self.items_of(row..row + 1), out)
    }

    fn largest(&self, rows: Range<usize>) -> usize {
        let count = longest(self.array, rows.clone(), |row| {
            self.array.value_length(row).as_usize()
        });
        let items = self.items_of(rows);
        largest_items(count, self.items.largest(items))
    }

    fn at_most(&self, row: usize) -> usize {
        items_at_most(self.items.as_ref(), self.items_of(row..row + 1))
    }
}

impl Cells for FixedLists<'_> {
    fn write(&self, row: usize, out: &mut Vec<u8>) -> Result<(), IqlebError> {
        if self.array.is_null(row) {
            return write_null(out);
        }
        write_items(self.items.as_ref(), self.items_of(row..row + 1), out)
    }

    fn largest(&self, rows: Range<usize>) -> usize {
        largest_items(
            self.array.value_length() as usize,
            self.items.largest(self.items_of(rows)),
        )
    }

    fn at_most(&self, row: usize) -> usize {
        items_at_most(self.items.as_ref(), self.items_of(row..row + 1))
    }
}

impl Cells for Maps<'_> {
    fn write(&self, row: usize, out: &mut Vec<u8>) -> Result<(), IqlebError> {
        if self.array.is_null(row) {
            return write_null(out);
        }
        let range = self.entries_of(row..row + 1);
        let mut seen = HashSet::with_capacity(range.len().min(MAX_PREALLOCATED_KEYS));
        out.push(b'{');
        for (index, entry) in range.enumerate() {
            let key = if self.keys.is_null(entry) {
                "null"
            } else {
                self.keys.value(entry)
            };
            if !seen.insert(key) {
                let column = self.column.text();
                return Err(map_key_collision(&column, key.to_string(), index));
            }
            if index > 0 {
                out.push(b',');
            }
            write_text(key, out);
            out.push(b':');
            self.values.write(entry, out)?;
        }
        out.push(b'}');
        Ok(())
    }

    fn largest(&self, rows: Range<usize>) -> usize {
        let count = longest(self.array, rows.clone(), |row| {
            self.array.value_length(row) as usize
        });
        let entries = self.entries_of(rows);
        let entry = Texts(self.keys)
            .largest(entries.clone())
            .saturating_add(self.values.largest(entries))
            .saturating_add(4);
        largest_items(count, entry)
    }

    fn at_most(&self, row: usize) -> usize {
        let entries = self.entries_of(row..row + 1);
        items_at_most(&Texts(self.keys), entries.clone())
            .saturating_add(items_at_most(self.values.as_ref(), entries))
    }
}

impl Cells for Objects<'_> {
    fn write(&self, row: usize, out: &mut Vec<u8>) -> Result<(), IqlebError> {
        if self.nulls.is_some_and(|nulls| nulls.is_null(row)) {
            return write_null(out);
        }
        if self.members.is_empty() {
            out.push(b'{');
        }
        for (key, cells) in &self.members {
            out.extend_from_slice(key);
            cells.write(row, out)?;
        }
        out.push(b'}');
        Ok(())
    }

    fn largest(&self, rows: Range<usize>) -> usize {
        self.members.iter().fold(4, |sum: usize, (key, cells)| {
            sum.saturating_add(key.len())
                .saturating_add(cells.largest(rows.clone()))
        })
    }

    fn at_most(&self, row: usize) -> usize {
        self.members.iter().fold(4, |sum: usize, (key, cells)| {
            sum.saturating_add(key.len())
                .saturating_add(cells.at_most(row))
        })
    }
}

impl<'a> Objects<'a> {
    pub(super) fn of_batch(batch: &'a RecordBatch, path: &'a Path) -> Option<Self> {
        let schema = batch.schema_ref();
        Self::new(schema.fields(), batch.columns(), None, None, path, 0)
    }

    fn new(
        fields: &'a Fields,
        columns: &'a [arrow::array::ArrayRef],
        nulls: Option<&'a NullBuffer>,
        parent: Option<Arc<ColumnPath<'a>>>,
        path: &'a Path,
        depth: u32,
    ) -> Option<Self> {
        let mut seen = HashSet::new();
        let members = fields
            .iter()
            .zip(columns)
            .map(|(field, array)| {
                let mut key = vec![if seen.is_empty() { b'{' } else { b',' }];
                if !seen.insert(field.name().as_str()) {
                    return None;
                }
                write_text(field.name(), &mut key);
                key.push(b':');
                let column = Arc::new(ColumnPath {
                    name: field.name(),
                    parent: parent.clone(),
                });
                let cells = cells(array.as_ref(), path, column, depth)?;
                Some((key, cells))
            })
            .collect::<Option<_>>()?;
        Some(Self { nulls, members })
    }
}

fn lists<'a, O: OffsetSizeTrait>(
    array: &'a GenericListArray<O>,
    path: &'a Path,
    column: Arc<ColumnPath<'a>>,
    depth: u32,
) -> Option<Column<'a>> {
    let items = cells(array.values().as_ref(), path, column, depth + 1)?;
    Some(Box::new(Lists { array, items }))
}

fn cells<'a>(
    array: &'a dyn Array,
    path: &'a Path,
    column: Arc<ColumnPath<'a>>,
    depth: u32,
) -> Option<Column<'a>> {
    macro_rules! integers {
        ($ty:ty) => {
            Box::new(Integers(array.as_primitive::<$ty>()))
        };
    }
    if depth >= MAX_NESTED_DEPTH && is_nested(array.data_type()) {
        return Some(Box::new(AlwaysNull));
    }
    Some(match array.data_type() {
        DataType::Boolean => Box::new(Booleans(array.as_boolean())),
        DataType::Int8 => integers!(Int8Type),
        DataType::Int16 => integers!(Int16Type),
        DataType::Int32 => integers!(Int32Type),
        DataType::Int64 => integers!(Int64Type),
        DataType::UInt8 => integers!(UInt8Type),
        DataType::UInt16 => integers!(UInt16Type),
        DataType::UInt32 => integers!(UInt32Type),
        DataType::UInt64 => integers!(UInt64Type),
        DataType::Float16 => Box::new(Floats(array.as_primitive::<Float16Type>(), |v| v.to_f64())),
        DataType::Float32 => Box::new(Floats(array.as_primitive::<Float32Type>(), f64::from)),
        DataType::Float64 => Box::new(Floats(array.as_primitive::<Float64Type>(), |v| v)),
        DataType::Utf8 => Box::new(Texts(array.as_string::<i32>())),
        DataType::LargeUtf8 => Box::new(Texts(array.as_string::<i64>())),
        DataType::Utf8View => Box::new(Texts(array.as_string_view())),
        DataType::Binary => Box::new(Binaries(array.as_binary::<i32>())),
        DataType::LargeBinary => Box::new(Binaries(array.as_binary::<i64>())),
        DataType::BinaryView => Box::new(Binaries(array.as_binary_view())),
        DataType::FixedSizeBinary(_) => Box::new(Binaries(array.as_fixed_size_binary())),
        DataType::Date32 => Box::new(Dates {
            array: array.as_primitive(),
            path,
            column,
        }),
        DataType::Timestamp(TimeUnit::Microsecond, None) => Box::new(Timestamps {
            array: array.as_primitive(),
            path,
            column,
        }),
        DataType::Struct(fields) => {
            let array = array.as_struct();
            Box::new(Objects::new(
                fields,
                array.columns(),
                array.nulls(),
                Some(column),
                path,
                depth + 1,
            )?)
        }
        DataType::List(_) => lists(array.as_list::<i32>(), path, column, depth)?,
        DataType::LargeList(_) => lists(array.as_list::<i64>(), path, column, depth)?,
        DataType::FixedSizeList(_, _) => {
            let array = array.as_fixed_size_list();
            let items = cells(array.values().as_ref(), path, column, depth + 1)?;
            Box::new(FixedLists { array, items })
        }
        DataType::Map(_, _) => {
            let array = array.as_map();
            let keys = array.keys().as_string_opt::<i32>()?;
            let values = cells(array.values().as_ref(), path, column.clone(), depth + 1)?;
            Box::new(Maps {
                array,
                keys,
                values,
                column,
            })
        }
        _ => Box::new(AlwaysNull),
    })
}
