use arrow::array::{Array, ArrayRef, AsArray, PrimitiveArray, RecordBatch, StringArray};
use arrow::datatypes::{ArrowPrimitiveType, DataType, Field, Schema, SchemaRef};
use arrow::datatypes::{Date32Type, Float64Type, Int64Type, TimestampMicrosecondType};
use std::path::Path;
use std::sync::Arc;

use crate::IqlebError;

use super::errors::first_rejected;
use super::padding::QuotedPadding;
use super::precision::{changed_digits, counted_schema, tallied};
use super::strict::{
    carries_utc_marker, is_padded, is_strict, strict_date, strict_float, strict_int,
    strict_timestamp, unpadded_float, unpadded_int,
};

pub(super) fn text_strict(schema: &SchemaRef) -> SchemaRef {
    Arc::new(Schema::new(
        schema
            .fields()
            .iter()
            .map(|f| match f.data_type() {
                dt if is_strict(dt) => Field::new(f.name(), DataType::Utf8, true),
                _ => f.as_ref().clone(),
            })
            .collect::<Vec<_>>(),
    ))
}

pub(super) fn strict_column<T: ArrowPrimitiveType>(
    text: &StringArray,
    parse: fn(&str) -> Option<T::Native>,
) -> Option<ArrayRef> {
    let values = text
        .iter()
        .map(|value| value.map_or(Some(T::Native::default()), parse))
        .collect::<Option<Vec<_>>>()?;
    Some(Arc::new(PrimitiveArray::<T>::new(
        values.into(),
        text.nulls().cloned(),
    )))
}

pub(super) fn text_columns<'a>(
    batch: &'a RecordBatch,
    schema: &Schema,
) -> Vec<Option<&'a StringArray>> {
    batch
        .columns()
        .iter()
        .zip(schema.fields())
        .map(|(column, field)| {
            is_strict(field.data_type()).then(|| {
                column
                    .as_any()
                    .downcast_ref::<StringArray>()
                    .expect("strict columns are decoded as text")
            })
        })
        .collect()
}

pub(super) fn padded_columns(
    texts: &[Option<&StringArray>],
    schema: &Schema,
    padding: &QuotedPadding,
) -> Vec<bool> {
    texts
        .iter()
        .zip(schema.fields())
        .enumerate()
        .map(|(at, (text, field))| match (text, field.data_type()) {
            (Some(text), DataType::Int64 | DataType::Float64) => {
                text.iter().flatten().any(is_padded) && padding.holds(at)
            }
            _ => false,
        })
        .collect()
}

pub(super) fn strict_text(
    batch: RecordBatch,
    schema: &SchemaRef,
    first_line: usize,
    padding: &QuotedPadding,
) -> Result<RecordBatch, IqlebError> {
    let texts = text_columns(&batch, schema);
    let quoted = padded_columns(&texts, schema, padding);
    let (mut changed, mut zones) = (Vec::new(), Vec::new());
    let columns = batch
        .columns()
        .iter()
        .enumerate()
        .zip(&texts)
        .zip(schema.fields())
        .zip(&quoted)
        .map(
            |((((at, column), text), field), quoted)| match (text, field.data_type()) {
                (Some(text), DataType::Date32) => strict_column::<Date32Type>(text, strict_date),
                (Some(text), DataType::Timestamp(..)) => {
                    strict_column::<TimestampMicrosecondType>(text, strict_timestamp).inspect(
                        |_| {
                            let cells = text
                                .iter()
                                .flatten()
                                .filter(|c| carries_utc_marker(c))
                                .count();
                            tallied(&mut zones, at, cells as u64);
                        },
                    )
                }
                (Some(text), DataType::Float64) => {
                    let parse = if *quoted {
                        unpadded_float
                    } else {
                        strict_float
                    };
                    strict_column::<Float64Type>(text, parse).inspect(|parsed| {
                        let cells = changed_digits(text, parsed.as_primitive::<Float64Type>());
                        tallied(&mut changed, at, cells);
                    })
                }
                (Some(text), _) if *quoted => strict_column::<Int64Type>(text, unpadded_int),
                (Some(text), _) => strict_column::<Int64Type>(text, strict_int),
                (None, _) => Some(column.clone()),
            },
        )
        .collect::<Option<Vec<_>>>()
        .ok_or_else(|| {
            first_rejected(&texts, &quoted, schema, first_line, 0)
                .expect("a batch that failed strict decoding holds a rejected value")
                .2
        })?;
    let schema = counted_schema(schema, changed, zones);
    RecordBatch::try_new(schema, columns).map_err(|e| IqlebError::read(Path::new(""), e))
}
