use arrow::array::{Array, ArrayRef, AsArray};
use arrow::buffer::NullBuffer;
use arrow::datatypes::{
    DataType, Date32Type, Float64Type, Int64Type, Schema, TimeUnit, TimestampMicrosecondType,
};
use parquet::basic::Compression;
use parquet::schema::types::ColumnDescPtr;
use std::ops::Range;

mod booleans;
mod bounds;
mod chunk;
mod compression;
mod deltas;
mod dictionary;
mod fixed;
mod hybrid;
mod texts;

pub(super) use chunk::FlatChunk;

const PAGE_ROWS: usize = 20_000;
const PAGE_BYTES: usize = 1024 * 1024;
const DICTIONARY_BYTES: usize = 1024 * 1024;
const NULLABLE_STEP_ROWS: usize = 1024;

fn encodes(data_type: &DataType) -> bool {
    matches!(
        data_type,
        DataType::Int64
            | DataType::Float64
            | DataType::Date32
            | DataType::Timestamp(TimeUnit::Microsecond, _)
            | DataType::Boolean
            | DataType::Utf8
    )
}

pub(super) fn encodes_all(schema: &Schema) -> bool {
    let mut fields = schema.fields().iter();
    fields.len() > 0 && fields.all(|field| field.is_nullable() && encodes(field.data_type()))
}

fn steps(
    rows: usize,
    nulls: Option<&NullBuffer>,
) -> impl Iterator<Item = (Range<usize>, Option<NullBuffer>)> + '_ {
    let step = match nulls {
        Some(nulls) if nulls.null_count() < rows => NULLABLE_STEP_ROWS,
        _ => PAGE_ROWS,
    };
    (0..rows).step_by(step).map(move |start| {
        let range = start..rows.min(start + step);
        let nulls = nulls.map(|nulls| nulls.slice(start, range.len()));
        (range, nulls)
    })
}

pub(super) struct FlatEncoder {
    compressor: compression::Compressor,
    numbers: dictionary::Numbers,
    texts: dictionary::Texts,
    indices: Vec<u32>,
    entries: Vec<usize>,
    dictionary_only: bool,
}

impl FlatEncoder {
    pub(super) fn new(
        compression: Compression,
        columns: usize,
        dictionary_only: bool,
    ) -> Option<Self> {
        Some(Self {
            compressor: compression::Compressor::new(compression)?,
            numbers: dictionary::Numbers::new(),
            texts: dictionary::Texts::new(),
            indices: Vec::new(),
            entries: (0..columns).map(|_| 0).collect(),
            dictionary_only,
        })
    }

    pub(super) fn encode(
        &mut self,
        column: &ColumnDescPtr,
        arrays: &[ArrayRef],
        at: usize,
    ) -> Option<FlatChunk> {
        let Self {
            compressor,
            numbers,
            texts,
            indices,
            entries,
            dictionary_only,
        } = self;
        indices.clear();
        macro_rules! fixed {
            ($kind:ty) => {{
                numbers.clear(entries[at]);
                let chunk = fixed::encode(
                    chunk::ChunkPages::new(column.clone(), compressor),
                    numbers,
                    indices,
                    arrays.iter().map(|array| {
                        (
                            array.as_primitive::<$kind>().values().as_ref(),
                            array.nulls(),
                        )
                    }),
                );
                entries[at] = numbers.values.len();
                chunk
            }};
        }
        match arrays.first()?.data_type() {
            DataType::Int64 => fixed!(Int64Type),
            DataType::Float64 => fixed!(Float64Type),
            DataType::Date32 => fixed!(Date32Type),
            DataType::Timestamp(TimeUnit::Microsecond, _) => fixed!(TimestampMicrosecondType),
            DataType::Boolean if !*dictionary_only => booleans::encode(
                chunk::ChunkPages::new(column.clone(), compressor),
                arrays.iter().map(|array| array.as_boolean()),
            ),
            DataType::Utf8 => {
                texts.clear(entries[at]);
                let chunk = texts::encode(
                    chunk::ChunkPages::new(column.clone(), compressor),
                    texts,
                    indices,
                    arrays.iter().map(|array| array.as_string::<i32>()),
                    *dictionary_only,
                );
                entries[at] = texts.len();
                chunk
            }
            _ => None,
        }
    }
}
