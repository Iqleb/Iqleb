use arrow::datatypes::{DataType, Field, TimeUnit};
use std::sync::Arc;

use crate::nested::MAX_NESTED_DEPTH;
use crate::IqlebError;

const MAX_PREALLOCATED_COLUMNS: usize = 16 * 1024;

fn nested_leaf_target(dt: &DataType) -> Option<DataType> {
    Some(match dt {
        DataType::Int64
        | DataType::UInt64
        | DataType::Float64
        | DataType::Utf8
        | DataType::Boolean
        | DataType::Date32
        | DataType::Binary
        | DataType::Timestamp(TimeUnit::Microsecond, None) => dt.clone(),
        DataType::Int8
        | DataType::Int16
        | DataType::Int32
        | DataType::UInt8
        | DataType::UInt16
        | DataType::UInt32 => DataType::Int64,
        DataType::Float16 | DataType::Float32 => DataType::Float64,
        DataType::LargeUtf8 | DataType::Utf8View => DataType::Utf8,
        DataType::Date64 => DataType::Date32,
        DataType::LargeBinary | DataType::BinaryView | DataType::FixedSizeBinary(_) => {
            DataType::Binary
        }
        DataType::Timestamp(_, _) => DataType::Timestamp(TimeUnit::Microsecond, None),
        DataType::Null => DataType::Utf8,
        _ => return None,
    })
}

pub(crate) fn normalize_nested(
    dt: &DataType,
    column: &str,
    depth: u32,
    unsupported: fn(&DataType, &str) -> IqlebError,
) -> Result<Option<DataType>, IqlebError> {
    if depth >= MAX_NESTED_DEPTH && crate::nested::is_nested(dt) {
        return Err(IqlebError::SchemaTooDeep {
            column: column.to_string(),
            limit: MAX_NESTED_DEPTH,
        });
    }
    Ok(match dt {
        DataType::Struct(fields) => {
            let mut out = Vec::with_capacity(fields.len().min(MAX_PREALLOCATED_COLUMNS));
            for f in fields {
                if let Some(normalized) =
                    normalize_nested(f.data_type(), column, depth + 1, unsupported)?
                {
                    out.push(super::retyped_field(f, normalized));
                }
            }
            (out.len() == fields.len()).then(|| DataType::Struct(out.into()))
        }
        DataType::List(f)
        | DataType::LargeList(f)
        | DataType::FixedSizeList(f, _)
        | DataType::ListView(f)
        | DataType::LargeListView(f) => {
            normalize_nested(f.data_type(), column, depth + 1, unsupported)?
                .map(|normalized| DataType::List(Arc::new(super::retyped_field(f, normalized))))
        }
        DataType::Dictionary(_, value) => {
            normalize_nested(value, column, depth, unsupported)?;
            None
        }
        DataType::RunEndEncoded(_, values) => {
            normalize_nested(values.data_type(), column, depth, unsupported)?;
            None
        }
        DataType::Map(entries, sorted) => {
            let DataType::Struct(kv) = entries.data_type() else {
                return Ok(None);
            };
            if kv.len() != 2 {
                return Ok(None);
            }
            let key = normalize_nested(kv[0].data_type(), column, depth + 1, unsupported)?;
            let value = normalize_nested(kv[1].data_type(), column, depth + 1, unsupported)?;
            let (Some(key), Some(value)) = (key, value) else {
                return Ok(None);
            };
            let entries = Field::new(
                entries.name(),
                DataType::Struct(
                    vec![
                        super::retyped_field(&kv[0], key).with_nullable(false),
                        super::retyped_field(&kv[1], value),
                    ]
                    .into(),
                ),
                false,
            );
            Some(DataType::Map(Arc::new(entries), *sorted))
        }
        DataType::Union(_, _) => return Err(unsupported(dt, column)),
        leaf => nested_leaf_target(leaf),
    })
}
