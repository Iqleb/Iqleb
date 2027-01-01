use super::normalize::binary_text_bound;
use super::plan::{FieldPlan, StringMode, ValuePlan};
use super::strict::MIN_AVRO_RECORD_BYTES;
use super::value::{record_field, unwrap_union};
use super::MAX_AVRO_ALLOCATION_BYTES;
use apache_avro::types::Value;

pub(super) fn estimate_record_bytes(value: &Value, fields: &[FieldPlan], depth: u32) -> usize {
    let Value::Record(values) = unwrap_union(value) else {
        return MAX_AVRO_ALLOCATION_BYTES.saturating_add(1);
    };
    fields
        .iter()
        .enumerate()
        .fold(0usize, |sum, (index, field)| {
            let value = record_field(values, &field.name, index);
            sum.saturating_add(field.name.len()).saturating_add(
                value.map_or(MAX_AVRO_ALLOCATION_BYTES, |value| {
                    estimate_planned_value_bytes(value, &field.value, depth)
                }),
            )
        })
        .max(MIN_AVRO_RECORD_BYTES)
}

fn estimate_planned_value_bytes(value: &Value, plan: &ValuePlan, depth: u32) -> usize {
    if depth >= crate::nested::MAX_NESTED_DEPTH {
        return MAX_AVRO_ALLOCATION_BYTES.saturating_add(1);
    }
    match plan {
        ValuePlan::Null => 1,
        ValuePlan::Nullable {
            value: value_plan,
            null_index,
            value_index,
        } => match value {
            Value::Union(index, _) if *index as usize == *null_index => {
                value_plan.null_buffer_bytes()
            }
            Value::Union(index, inner) if *index as usize == *value_index => {
                estimate_planned_value_bytes(inner, value_plan, depth)
            }
            _ => MAX_AVRO_ALLOCATION_BYTES.saturating_add(1),
        },
        ValuePlan::UnionText(branches) => match value {
            Value::Union(index, inner) => branches.get(*index as usize).map_or(
                MAX_AVRO_ALLOCATION_BYTES.saturating_add(1),
                |branch| {
                    estimate_planned_text_bytes(inner, branch, depth)
                        .saturating_add(crate::binary::TEXT_ESCAPE_PREFIX.len())
                },
            ),
            _ => MAX_AVRO_ALLOCATION_BYTES.saturating_add(1),
        },
        ValuePlan::Integer
        | ValuePlan::Float
        | ValuePlan::Boolean
        | ValuePlan::Date
        | ValuePlan::Timestamp => 32,
        ValuePlan::String(mode) => match (mode, unwrap_union(value)) {
            (StringMode::Native, Value::String(value) | Value::Enum(_, value)) => value.len(),
            (StringMode::Native, Value::Uuid(_)) => 36,
            (StringMode::Uuid, Value::String(value)) => value.len().max(36),
            (StringMode::Uuid, Value::Uuid(_)) => 36,
            (StringMode::Decimal { scale }, Value::Decimal(value)) => {
                decimal_digit_bound(value, *scale)
            }
            (StringMode::Time, _) => 32,
            (_, value) => estimate_value_bytes(value, depth).saturating_mul(6),
        },
        ValuePlan::Binary | ValuePlan::FixedSizeBinary(_) => match unwrap_union(value) {
            Value::Bytes(value) | Value::Fixed(_, value) => binary_text_bound(value.len()),
            _ => MAX_AVRO_ALLOCATION_BYTES.saturating_add(1),
        },
        ValuePlan::List(item) => match unwrap_union(value) {
            Value::Array(values) => values.iter().fold(0usize, |sum, value| {
                sum.saturating_add(estimate_planned_value_bytes(value, item, depth + 1))
            }),
            _ => MAX_AVRO_ALLOCATION_BYTES.saturating_add(1),
        },
        ValuePlan::Map(value_plan) => match unwrap_union(value) {
            Value::Map(values) => values.iter().fold(0usize, |sum, (key, value)| {
                sum.saturating_add(key.len())
                    .saturating_add(estimate_planned_value_bytes(value, value_plan, depth + 1))
            }),
            _ => MAX_AVRO_ALLOCATION_BYTES.saturating_add(1),
        },
        ValuePlan::Struct(fields) => match unwrap_union(value) {
            Value::Record(values) => {
                fields
                    .iter()
                    .enumerate()
                    .fold(0usize, |sum, (index, field)| {
                        sum.saturating_add(field.name.len()).saturating_add(
                            record_field(values, &field.name, index).map_or(
                                MAX_AVRO_ALLOCATION_BYTES,
                                |value| {
                                    estimate_planned_value_bytes(value, &field.value, depth + 1)
                                },
                            ),
                        )
                    })
            }
            _ => MAX_AVRO_ALLOCATION_BYTES.saturating_add(1),
        },
    }
}

fn estimate_planned_text_bytes(value: &Value, plan: &ValuePlan, depth: u32) -> usize {
    match plan {
        ValuePlan::List(_) | ValuePlan::Map(_) | ValuePlan::Struct(_) => {
            estimate_planned_value_bytes(value, plan, depth).saturating_mul(6)
        }
        _ => estimate_planned_value_bytes(value, plan, depth),
    }
}

pub(super) fn decimal_digit_bound(value: &apache_avro::Decimal, scale: usize) -> usize {
    let payload_len = Vec::<u8>::try_from(value).map_or(0, |raw| raw.len());
    let digits = payload_len.saturating_mul(5).saturating_add(1) / 2 + 2;
    digits.max(scale.saturating_add(3))
}

pub(super) fn estimate_value_bytes(value: &Value, depth: u32) -> usize {
    if depth >= crate::nested::MAX_NESTED_DEPTH {
        return MAX_AVRO_ALLOCATION_BYTES;
    }
    match unwrap_union(value) {
        Value::Null
        | Value::Boolean(_)
        | Value::Int(_)
        | Value::Long(_)
        | Value::Float(_)
        | Value::Double(_)
        | Value::Date(_)
        | Value::TimeMillis(_)
        | Value::TimeMicros(_)
        | Value::TimestampMillis(_)
        | Value::TimestampMicros(_)
        | Value::TimestampNanos(_)
        | Value::LocalTimestampMillis(_)
        | Value::LocalTimestampMicros(_)
        | Value::LocalTimestampNanos(_)
        | Value::Duration(_)
        | Value::Uuid(_) => 32,
        Value::Decimal(value) => decimal_digit_bound(value, 0),
        Value::BigDecimal(_) => MAX_AVRO_ALLOCATION_BYTES,
        Value::Bytes(value) | Value::Fixed(_, value) => value.len(),
        Value::String(value) => value.len(),
        Value::Enum(_, value) => value.len(),
        Value::Array(values) => values.iter().fold(0usize, |sum, value| {
            sum.saturating_add(estimate_value_bytes(value, depth + 1))
        }),
        Value::Map(values) => values.iter().fold(0usize, |sum, (key, value)| {
            sum.saturating_add(key.len())
                .saturating_add(estimate_value_bytes(value, depth + 1))
        }),
        Value::Record(values) => values.iter().fold(0usize, |sum, (key, value)| {
            sum.saturating_add(key.len())
                .saturating_add(estimate_value_bytes(value, depth + 1))
        }),
        Value::Union(_, _) => unreachable!("unwrapped above"),
    }
}
