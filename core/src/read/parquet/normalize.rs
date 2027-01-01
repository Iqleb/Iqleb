use arrow::array::{make_array, Array, ArrayData, ArrayRef, RecordBatch};
use arrow::compute::{cast_with_options, CastOptions};
use arrow::datatypes::{DataType, Field, FieldRef, SchemaRef, TimeUnit};
use arrow::error::ArrowError;
use std::path::Path;

use crate::read::nested_leaf::normalize_nested;
use crate::{Detail, IqlebError};

const MAX_PREALLOCATED_COLUMNS: usize = 16 * 1024;

#[derive(Clone)]
pub(crate) enum Normalize {
    Keep,
    Cast(DataType),
    Time,
    Iso8601,
    NestedToJson,
}

pub(crate) fn plan_for(field: &Field) -> Result<(DataType, Normalize), IqlebError> {
    let dt = field.data_type();
    let dt = match dt {
        DataType::Dictionary(_, value) => value.as_ref(),
        other => other,
    };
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
            Some(target) if target == *dt => (target, Normalize::Keep),
            Some(target) if arrow::compute::can_cast_types(dt, &target) => {
                (target.clone(), Normalize::Cast(target))
            }
            _ => (DataType::Utf8, Normalize::NestedToJson),
        },
        nested => return Err(unsupported(nested, field.name())),
    };
    Ok(plan)
}

pub(super) fn unsupported(dt: &DataType, column: &str) -> IqlebError {
    IqlebError::UnsupportedParquetColumn {
        column: column.to_string(),
        datatype: dt.to_string(),
    }
}

fn masks(data: &ArrayData, child: &ArrayData) -> bool {
    let (Some(parent), Some(nulls)) = (data.nulls(), child.nulls()) else {
        return false;
    };
    matches!(data.data_type(), DataType::Struct(_)) && parent.contains(nulls)
}

fn clear_masked_nulls(
    data: &ArrayData,
    spare_masked: bool,
) -> Result<Option<ArrayData>, ArrowError> {
    let fields: Vec<FieldRef> = match data.data_type() {
        DataType::Struct(fields) => fields.iter().cloned().collect(),
        DataType::List(f)
        | DataType::LargeList(f)
        | DataType::FixedSizeList(f, _)
        | DataType::ListView(f)
        | DataType::LargeListView(f)
        | DataType::Map(f, _) => vec![f.clone()],
        _ => return Ok(None),
    };
    let mut changed = false;
    let mut children = Vec::with_capacity(fields.len().min(MAX_PREALLOCATED_COLUMNS));
    for (child, field) in data.child_data().iter().zip(&fields) {
        let mut child = match clear_masked_nulls(child, spare_masked)? {
            Some(cleared) => {
                changed = true;
                cleared
            }
            None => child.clone(),
        };
        if !field.is_nullable() && child.nulls().is_some() && !(spare_masked && masks(data, &child))
        {
            child = child.into_builder().nulls(None).build()?;
            changed = true;
        }
        children.push(child);
    }
    if !changed {
        return Ok(None);
    }
    data.clone()
        .into_builder()
        .child_data(children)
        .build()
        .map(Some)
}

pub(crate) fn normalize_batch(
    path: &Path,
    schema: &SchemaRef,
    plans: &[Normalize],
    marked_times: bool,
    batch: RecordBatch,
) -> Result<RecordBatch, IqlebError> {
    let cast_columns: Vec<(&str, &ArrayRef)> = plans
        .iter()
        .enumerate()
        .filter(|(_, plan)| matches!(plan, Normalize::Cast(_)))
        .map(|(idx, _)| (schema.field(idx).name().as_str(), batch.column(idx)))
        .collect();
    super::views::check_expansion(path, &cast_columns, super::views::expansion_limit())?;
    let mut columns: Vec<ArrayRef> = Vec::with_capacity(plans.len().min(MAX_PREALLOCATED_COLUMNS));
    for (idx, plan) in plans.iter().enumerate() {
        let source = batch.column(idx);
        let name = schema.field(idx).name();
        let out_of_range = |e| IqlebError::ValueOutOfRange {
            column: name.clone(),
            also: Vec::new(),
            rejected: Vec::new(),
            detail: Detail::foreign(e),
        };
        let column = match plan {
            Normalize::Keep => clear_masked_nulls(&source.to_data(), true)
                .map_err(out_of_range)?
                .map_or_else(|| source.clone(), make_array),
            Normalize::Cast(target) => {
                let options = CastOptions {
                    safe: false,
                    ..Default::default()
                };
                super::refuse_unit_overflow(source, path, name)?;
                let cleared = clear_masked_nulls(&source.to_data(), false).map_err(out_of_range)?;
                let source = cleared.map_or_else(|| source.clone(), make_array);
                match super::decimal_text(&source) {
                    Some(text) if *target == DataType::Utf8 => text,
                    _ => cast_with_options(&source, target, &options).map_err(out_of_range)?,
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
    RecordBatch::try_new(schema.clone(), columns).map_err(|e| IqlebError::ReadFailed {
        path: path.display().to_string(),
        detail: Detail::foreign(e),
    })
}
