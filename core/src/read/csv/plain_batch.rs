use arrow::array::{
    ArrayRef, BooleanArray, NullBufferBuilder, PrimitiveArray, RecordBatch, StringArray,
};
use arrow::buffer::OffsetBuffer;
use arrow::datatypes::{
    ArrowPrimitiveType, DataType, Date32Type, Float64Type, Int64Type, SchemaRef,
    TimestampMicrosecondType,
};
use std::sync::Arc;

use super::cells;
use super::padding::QuotedPadding;
use super::precision::{counted_schema, tallied};
use super::separators::{field_ends, Ends};

const MAX_PREALLOCATED_ROWS: usize = 8 * 1024;
const TEXT_BYTES: usize = 1024;

#[derive(Clone, Copy)]
struct Records<'a> {
    bytes: &'a [u8],
    ends: &'a [u32],
    columns: usize,
    delimiter: u8,
}

impl<'a> Records<'a> {
    fn rows(&self) -> usize {
        self.ends.len() / self.columns
    }

    fn cells(self, column: usize) -> impl Iterator<Item = Option<&'a [u8]>> {
        let Self {
            bytes,
            ends,
            columns,
            delimiter,
        } = self;
        let ends_record = column + 1 == columns;
        ends.chunks_exact(columns)
            .enumerate()
            .map(move |(row, record)| {
                let end = record[column] as usize;
                let mut start = match (column, row) {
                    (0, 0) => 0,
                    (0, _) => ends[row * columns - 1] as usize + 1,
                    _ => record[column - 1] as usize + 1,
                };
                while column == 0 && start < end && matches!(bytes[start], b'\n' | b'\r') {
                    start += 1;
                }
                let closed = match bytes.get(end) {
                    Some(b'\n' | b'\r') | None => ends_record,
                    Some(&byte) => !ends_record && byte == delimiter,
                };
                bytes.get(start..end).filter(|_| closed)
            })
    }
}

fn unquoted(cell: &[u8]) -> &[u8] {
    match cell {
        [b'"', inner @ .., b'"'] => inner,
        _ => cell,
    }
}

fn typed<T: ArrowPrimitiveType>(
    records: &Records,
    column: usize,
    mut parse: impl FnMut(&[u8]) -> Option<T::Native>,
) -> Option<ArrayRef> {
    let rows = records.rows();
    let mut values = Vec::new();
    let mut valid = NullBufferBuilder::new(rows);
    for cell in records.cells(column) {
        let cell = unquoted(cell?);
        if cell.is_empty() {
            values.push(T::Native::default());
            valid.append_null();
        } else {
            values.push(parse(cell)?);
            valid.append_non_null();
        }
    }
    Some(Arc::new(PrimitiveArray::<T>::new(
        values.into(),
        valid.finish(),
    )))
}

fn booleans(records: &Records, column: usize) -> Option<ArrayRef> {
    let cells = records.cells(column).map(|cell| {
        let cell = unquoted(cell?);
        if cell.is_empty() {
            Some(None)
        } else {
            cells::boolean(cell).map(Some)
        }
    });
    let array = cells.collect::<Option<BooleanArray>>()?;
    Some(Arc::new(array))
}

fn append_text(values: &mut Vec<u8>, cell: &[u8]) {
    let mut rest = unquoted(cell);
    let mut single = Vec::new();
    if rest.len() < cell.len() {
        while let Some(at) = memchr::memchr(b'"', rest) {
            single.extend_from_slice(&rest[..=at]);
            rest = rest.get(at + 2..).unwrap_or_default();
        }
    }
    if single.is_empty() {
        values.extend_from_slice(rest);
    } else {
        single.extend_from_slice(rest);
        values.extend_from_slice(&single);
    }
}

fn texts(records: &Records, column: usize) -> Option<ArrayRef> {
    let rows = records.rows();
    let mut offsets = Vec::with_capacity(rows.min(MAX_PREALLOCATED_ROWS) + 1);
    offsets.push(0);
    let mut values = Vec::with_capacity(TEXT_BYTES);
    let mut valid = NullBufferBuilder::new(rows);
    for cell in records.cells(column) {
        let cell = cell?;
        if unquoted(cell).is_empty() {
            valid.append_null();
        } else {
            append_text(&mut values, cell);
            valid.append_non_null();
        }
        offsets.push(values.len() as i32);
    }
    let offsets = OffsetBuffer::new(offsets.into());
    StringArray::try_new(offsets, values.into(), valid.finish())
        .ok()
        .map(|array| Arc::new(array) as ArrayRef)
}

pub(super) fn plain_batch(
    bytes: &[u8],
    delimiter: u8,
    schema: &SchemaRef,
    padding: &QuotedPadding,
    ends: &mut Ends,
) -> Option<RecordBatch> {
    let columns = schema.fields().len();
    let mut decoded = |unix_lines: bool| {
        field_ends(bytes, delimiter, unix_lines, ends)?;
        if bytes
            .last()
            .is_some_and(|byte| !matches!(byte, b'\n' | b'\r'))
        {
            ends.push(bytes.len());
        }
        let records = Records {
            bytes,
            ends: ends.found(),
            columns,
            delimiter,
        };
        decoded_batch(records, schema, padding)
    };
    let unix_lines = columns > 1 && memchr::memchr(b'\r', bytes).is_none();
    unix_lines
        .then(|| decoded(true))
        .flatten()
        .or_else(|| decoded(false))
}

fn decoded_batch(
    records: Records,
    schema: &SchemaRef,
    padding: &QuotedPadding,
) -> Option<RecordBatch> {
    if !records.ends.len().is_multiple_of(records.columns) {
        return None;
    }
    let (mut changed, mut zones) = (Vec::new(), Vec::new());
    let arrays = schema
        .fields()
        .iter()
        .enumerate()
        .map(|(at, field)| {
            let refuses_padding = || padding.holds(at);
            match field.data_type() {
                DataType::Int64 => {
                    typed::<Int64Type>(&records, at, |cell| cells::int(cell, refuses_padding))
                }
                DataType::Float64 => {
                    let mut cells = 0;
                    let array = typed::<Float64Type>(&records, at, |cell| {
                        let (value, changes) = cells::float(cell, refuses_padding);
                        cells += u64::from(changes);
                        value
                    });
                    tallied(&mut changed, at, cells);
                    array
                }
                DataType::Date32 => typed::<Date32Type>(&records, at, cells::date),
                DataType::Timestamp(..) => {
                    let mut cells = 0;
                    let array = typed::<TimestampMicrosecondType>(&records, at, |cell| {
                        let (value, marked) = cells::timestamp(cell);
                        cells += u64::from(marked);
                        value
                    });
                    tallied(&mut zones, at, cells);
                    array
                }
                DataType::Boolean => booleans(&records, at),
                DataType::Utf8 => texts(&records, at),
                _ => None,
            }
        })
        .collect::<Option<Vec<_>>>()?;
    RecordBatch::try_new(counted_schema(schema, changed, zones), arrays).ok()
}
