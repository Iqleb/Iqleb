use arrow::array::{
    make_array, Array, ArrayData, ArrayRef, BooleanArray, Date64Array, FixedSizeListArray,
    ListArray, RecordBatch,
};
use arrow::buffer::OffsetBuffer;
use arrow::compute::{cast, cast_with_options, filter, CastOptions};
use arrow::datatypes::{DataType, Date64Type, Field, FieldRef, SchemaRef, TimeUnit};
use arrow::error::ArrowError;
use std::path::Path;
use std::sync::Arc;

use super::errors::{expansion_limit, refuse};
use crate::read::nested_leaf::normalize_nested;
use crate::{Detail, IqlebError};

const MAX_PREALLOCATED_FIELDS: usize = 1 << 12;

#[derive(Clone)]
pub(super) enum Normalize {
    Keep,
    Cast(DataType),
    Time,
    Iso8601,
    NestedToJson,
}

pub(super) fn plan_for(field: &Field) -> Result<(DataType, Normalize), IqlebError> {
    let dt = super::decoded_type(field.data_type());
    let plan = match dt {
        DataType::Int64
        | DataType::UInt64
        | DataType::Float64
        | DataType::Utf8
        | DataType::Boolean
        | DataType::Date32
        | DataType::Binary
        | DataType::Timestamp(TimeUnit::Microsecond, None) => {
            if field.data_type() == dt {
                (dt.clone(), Normalize::Keep)
            } else {
                (dt.clone(), Normalize::Cast(dt.clone()))
            }
        }
        DataType::Int8
        | DataType::Int16
        | DataType::Int32
        | DataType::UInt8
        | DataType::UInt16
        | DataType::UInt32 => (DataType::Int64, Normalize::Cast(DataType::Int64)),
        DataType::Float16 | DataType::Float32 => {
            (DataType::Float64, Normalize::Cast(DataType::Float64))
        }
        DataType::LargeUtf8 | DataType::Utf8View => {
            (DataType::Utf8, Normalize::Cast(DataType::Utf8))
        }
        DataType::Date64 => (DataType::Date32, Normalize::Cast(DataType::Date32)),
        DataType::Timestamp(_, _) => (
            DataType::Timestamp(TimeUnit::Microsecond, None),
            Normalize::Cast(DataType::Timestamp(TimeUnit::Microsecond, None)),
        ),
        DataType::Duration(_) | DataType::Interval(_) => (DataType::Utf8, Normalize::Iso8601),
        DataType::Time32(_) | DataType::Time64(_) => (DataType::Utf8, Normalize::Time),
        DataType::Decimal32(_, _)
        | DataType::Decimal64(_, _)
        | DataType::Decimal128(_, _)
        | DataType::Decimal256(_, _) => (DataType::Utf8, Normalize::Cast(DataType::Utf8)),
        DataType::LargeBinary | DataType::BinaryView | DataType::FixedSizeBinary(_) => {
            (DataType::Binary, Normalize::Cast(DataType::Binary))
        }
        DataType::Null => (DataType::Utf8, Normalize::Cast(DataType::Utf8)),
        DataType::Struct(_)
        | DataType::List(_)
        | DataType::LargeList(_)
        | DataType::ListView(_)
        | DataType::LargeListView(_)
        | DataType::FixedSizeList(_, _)
        | DataType::Map(_, _) => match normalize_nested(dt, field.name(), 0, unsupported)? {
            Some(target) if target == *dt && field.data_type() == dt => (target, Normalize::Keep),
            Some(target) if arrow::compute::can_cast_types(dt, &target) => {
                (target.clone(), Normalize::Cast(target))
            }
            _ => (DataType::Utf8, Normalize::NestedToJson),
        },
        nested => return Err(unsupported(nested, field.name())),
    };
    Ok(plan)
}

fn unsupported(dt: &DataType, column: &str) -> IqlebError {
    IqlebError::UnsupportedArrowColumn {
        column: column.to_string(),
        datatype: dt.to_string(),
    }
}

const MILLIS_PER_DAY: i64 = 86_400_000;

fn floor_date64_leaves(array: &ArrayRef) -> Result<ArrayRef, ArrowError> {
    floor_date64_data(array.to_data()).map(make_array)
}

fn floor_date64_data(data: ArrayData) -> Result<ArrayData, ArrowError> {
    if data.data_type() == &DataType::Date64 {
        let floored = Date64Array::from(data).try_unary::<_, Date64Type, _>(|millis| {
            i32::try_from(millis.div_euclid(MILLIS_PER_DAY))
                .map(|days| i64::from(days) * MILLIS_PER_DAY)
                .map_err(|_| {
                    ArrowError::CastError(format!(
                        "Cannot cast Date64 value {millis} to Date32 without overflow"
                    ))
                })
        })?;
        return Ok(floored.into_data());
    }
    if data.child_data().is_empty() {
        return Ok(data);
    }
    let children = data
        .child_data()
        .iter()
        .cloned()
        .map(floor_date64_data)
        .collect::<Result<Vec<_>, _>>()?;
    let fixed_size = matches!(data.data_type(), DataType::FixedSizeList(_, _));
    let data_type = match data.data_type() {
        DataType::FixedSizeList(item, size) => {
            DataType::FixedSizeList(listified_field(item), *size)
        }
        other => listified(other),
    };
    let data = data
        .into_builder()
        .data_type(data_type)
        .child_data(children)
        .build()?;
    if fixed_size {
        return list_of_fixed_size(data);
    }
    Ok(data)
}

fn list_of_fixed_size(data: ArrayData) -> Result<ArrayData, ArrowError> {
    let fixed = FixedSizeListArray::from(data);
    let DataType::FixedSizeList(field, size) = fixed.data_type().clone() else {
        unreachable!("a fixed-size list array has a fixed-size list type");
    };
    let (Some(parents), Some(_), false) =
        (fixed.nulls(), fixed.values().nulls(), field.is_nullable())
    else {
        return Ok(ListArray::from(fixed).into_data());
    };
    let kept = BooleanArray::new(parents.expand(size as usize).into_inner(), None);
    let lengths = parents
        .iter()
        .map(|valid| if valid { size as usize } else { 0 });
    Ok(ListArray::try_new(
        field,
        OffsetBuffer::from_lengths(lengths),
        filter(fixed.values(), &kept)?,
        Some(parents.clone()),
    )?
    .into_data())
}

fn listified_field(field: &FieldRef) -> FieldRef {
    Arc::new(
        field
            .as_ref()
            .clone()
            .with_data_type(listified(field.data_type())),
    )
}

fn listified(data_type: &DataType) -> DataType {
    match data_type {
        DataType::FixedSizeList(item, _) | DataType::List(item) => {
            DataType::List(listified_field(item))
        }
        DataType::LargeList(item) => DataType::LargeList(listified_field(item)),
        DataType::ListView(item) => DataType::ListView(listified_field(item)),
        DataType::LargeListView(item) => DataType::LargeListView(listified_field(item)),
        DataType::Struct(fields) => DataType::Struct(fields.iter().map(listified_field).collect()),
        DataType::Map(entries, sorted) => DataType::Map(listified_field(entries), *sorted),
        other => other.clone(),
    }
}

fn decoded_temporal(source: &ArrayRef) -> Result<ArrayRef, ArrowError> {
    let decoded = super::decoded_type(source.data_type());
    if decoded == source.data_type() || !decoded.is_temporal() {
        return Ok(source.clone());
    }
    cast(source, decoded)
}

pub(super) fn normalize_batch(
    path: &Path,
    schema: &SchemaRef,
    plans: &[Normalize],
    marked_times: bool,
    batch: RecordBatch,
) -> Result<RecordBatch, IqlebError> {
    let planned = |wanted: fn(&Normalize) -> bool| -> Vec<(&str, &ArrayRef)> {
        plans
            .iter()
            .enumerate()
            .filter(|(_, plan)| wanted(plan))
            .map(|(idx, _)| (schema.field(idx).name().as_str(), batch.column(idx)))
            .collect()
    };
    super::views::check_plan_expansion(
        path,
        &planned(|plan| matches!(plan, Normalize::Cast(_))),
        &planned(|plan| matches!(plan, Normalize::NestedToJson)),
        expansion_limit(),
    )?;
    let run_end_columns: Vec<(&str, &ArrayRef)> = schema
        .fields()
        .iter()
        .zip(batch.columns())
        .map(|(field, column)| (field.name().as_str(), column))
        .collect();
    super::views::check_run_end_expansion(path, &run_end_columns)?;
    super::views::check_declared_counts(path, &run_end_columns)?;
    let mut columns: Vec<ArrayRef> = Vec::with_capacity(plans.len().min(MAX_PREALLOCATED_FIELDS));
    for (idx, plan) in plans.iter().enumerate() {
        let name = schema.field(idx).name();
        let out_of_range = |e| IqlebError::ValueOutOfRange {
            column: name.clone(),
            also: Vec::new(),
            rejected: Vec::new(),
            detail: Detail::foreign(e),
        };
        let source = &decoded_temporal(batch.column(idx)).map_err(out_of_range)?;
        let column = match plan {
            Normalize::Keep => source.clone(),
            Normalize::Cast(target) => {
                let options = CastOptions {
                    safe: false,
                    ..Default::default()
                };
                super::refuse_unit_overflow(source, path, name)?;
                match super::decimal_text(source) {
                    Some(text) if *target == DataType::Utf8 => text,
                    _ => {
                        let floored = floor_date64_leaves(source).map_err(|e| {
                            IqlebError::ValueOutOfRange {
                                column: name.clone(),
                                also: Vec::new(),
                                rejected: Vec::new(),
                                detail: Detail::read_refused(e),
                            }
                        })?;
                        cast_with_options(&floored, target, &options).map_err(out_of_range)?
                    }
                }
            }
            Normalize::Time => crate::nested::time_to_text(source, path, name, marked_times)?,
            Normalize::Iso8601 => crate::interval::iso_8601_column(source).map_err(out_of_range)?,
            Normalize::NestedToJson => {
                crate::nested::nested_to_json_cells(source, path, name, marked_times)?
            }
        };
        columns.push(column);
    }
    let rows = batch.num_rows();
    if let Some((idx, column)) = columns.iter().enumerate().find(|(_, c)| c.len() != rows) {
        return Err(refuse(
            path,
            &format!(
                "column '{}' kept {} of {rows} rows while its type was normalized",
                schema.field(idx).name(),
                column.len()
            ),
        ));
    }
    RecordBatch::try_new(schema.clone(), columns).map_err(|e| IqlebError::ReadFailed {
        path: path.display().to_string(),
        detail: Detail::foreign(e),
    })
}
