use super::errors::{invalid, invalid_library};
use super::schema::{ensure_depth, ensure_not_recursive};
use crate::note::{leaf_changes, ChangeClass, ColumnChange};
use crate::stats::Order;
use crate::IqlebError;
use apache_avro::schema::{NamesRef, Schema as AvroSchema, UuidSchema};
use arrow::datatypes::{DataType, Field, TimeUnit};
use std::collections::HashSet;
use std::path::Path;
use std::sync::Arc;

#[cfg(test)]
thread_local! {
    pub(super) static CHANGE_STEPS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[derive(Clone)]
pub(super) struct FieldPlan {
    pub(super) name: String,
    pub(super) value: ValuePlan,
}

#[derive(Clone)]
pub(super) enum ValuePlan {
    Null,
    Nullable {
        value: Box<ValuePlan>,
        null_index: usize,
        value_index: usize,
    },
    Integer,
    Float,
    String(StringMode),
    Binary,
    FixedSizeBinary(i32),
    Boolean,
    Date,
    Timestamp,
    UnionText(Vec<ValuePlan>),
    List(Box<ValuePlan>),
    Map(Box<ValuePlan>),
    Struct(Vec<FieldPlan>),
}

#[derive(Clone, Copy)]
pub(super) enum StringMode {
    Native,
    Uuid,
    Decimal { scale: usize },
    Time,
    Render,
}

impl ValuePlan {
    pub(super) fn null_buffer_bytes(&self) -> usize {
        match self {
            Self::FixedSizeBinary(size) => *size as usize,
            Self::Nullable { value, .. } => value.null_buffer_bytes(),
            Self::Struct(fields) => fields.iter().fold(0usize, |sum, field| {
                sum.saturating_add(field.value.null_buffer_bytes())
            }),
            _ => 1,
        }
    }

    pub(super) fn decimal_scale(&self) -> Option<usize> {
        match self {
            Self::Nullable { value, .. } => value.decimal_scale(),
            Self::String(StringMode::Decimal { scale }) => Some(*scale),
            _ => None,
        }
    }

    pub(super) fn arrow_type(&self) -> DataType {
        match self {
            ValuePlan::Null => DataType::Utf8,
            ValuePlan::Nullable { value, .. } => value.arrow_type(),
            ValuePlan::Integer => DataType::Int64,
            ValuePlan::Float => DataType::Float64,
            ValuePlan::String(_) => DataType::Utf8,
            ValuePlan::Binary => DataType::Binary,
            ValuePlan::FixedSizeBinary(size) => DataType::FixedSizeBinary(*size),
            ValuePlan::Boolean => DataType::Boolean,
            ValuePlan::Date => DataType::Date32,
            ValuePlan::Timestamp => DataType::Timestamp(TimeUnit::Microsecond, None),
            ValuePlan::UnionText(_) => DataType::Utf8,
            ValuePlan::List(item) => {
                DataType::List(Arc::new(Field::new("item", item.arrow_type(), true)))
            }
            ValuePlan::Map(value) => DataType::Map(
                Arc::new(Field::new(
                    "entries",
                    DataType::Struct(
                        vec![
                            Field::new("key", DataType::Utf8, false),
                            Field::new("value", value.arrow_type(), true),
                        ]
                        .into(),
                    ),
                    false,
                )),
                false,
            ),
            ValuePlan::Struct(fields) => DataType::Struct(
                fields
                    .iter()
                    .map(|field| Field::new(&field.name, field.value.arrow_type(), true))
                    .collect::<Vec<_>>()
                    .into(),
            ),
        }
    }
}

pub(super) fn needs_strict_union_eof_validation(plan: &ValuePlan) -> bool {
    match plan {
        ValuePlan::Nullable {
            value, null_index, ..
        } => *null_index == 0 || needs_strict_union_eof_validation(value),
        ValuePlan::UnionText(branches) => {
            matches!(branches.first(), Some(ValuePlan::Null))
                || branches.iter().any(needs_strict_union_eof_validation)
        }
        ValuePlan::List(item) | ValuePlan::Map(item) => needs_strict_union_eof_validation(item),
        ValuePlan::Struct(fields) => fields
            .iter()
            .any(|field| needs_strict_union_eof_validation(&field.value)),
        ValuePlan::Null
        | ValuePlan::Integer
        | ValuePlan::Float
        | ValuePlan::String(_)
        | ValuePlan::Binary
        | ValuePlan::FixedSizeBinary(_)
        | ValuePlan::Boolean
        | ValuePlan::Date
        | ValuePlan::Timestamp => false,
    }
}

pub(super) fn plan_value(
    schema: &AvroSchema,
    names: &NamesRef<'_>,
    column: &str,
    depth: u32,
    stack: &mut Vec<String>,
    path: &Path,
) -> Result<ValuePlan, IqlebError> {
    match schema {
        AvroSchema::Null => Ok(ValuePlan::Null),
        AvroSchema::Boolean => Ok(ValuePlan::Boolean),
        AvroSchema::Int | AvroSchema::Long => Ok(ValuePlan::Integer),
        AvroSchema::Float | AvroSchema::Double => Ok(ValuePlan::Float),
        AvroSchema::Bytes => Ok(ValuePlan::Binary),
        AvroSchema::Fixed(fixed) => Ok(ValuePlan::FixedSizeBinary(
            i32::try_from(fixed.size).map_err(|error| invalid_library(path, error))?,
        )),
        AvroSchema::String | AvroSchema::Enum(_) | AvroSchema::Uuid(UuidSchema::Bytes | UuidSchema::Fixed(_)) => {
            Ok(ValuePlan::String(StringMode::Native))
        }
        AvroSchema::Uuid(UuidSchema::String) => Ok(ValuePlan::String(StringMode::Uuid)),
        AvroSchema::Date => Ok(ValuePlan::Date),
        AvroSchema::TimestampMillis
        | AvroSchema::TimestampMicros
        | AvroSchema::TimestampNanos
        | AvroSchema::LocalTimestampMillis
        | AvroSchema::LocalTimestampMicros
        | AvroSchema::LocalTimestampNanos => Ok(ValuePlan::Timestamp),
        AvroSchema::Decimal(decimal) => Ok(ValuePlan::String(StringMode::Decimal {
            scale: decimal.scale,
        })),
        AvroSchema::BigDecimal => Err(invalid(
            path,
            format!(
                "column '{column}' uses Avro big-decimal, whose exponent can expand without a safe text bound"
            ),
        )),
        AvroSchema::TimeMillis | AvroSchema::TimeMicros => Ok(ValuePlan::String(StringMode::Time)),
        AvroSchema::Duration(_) => Ok(ValuePlan::String(StringMode::Render)),
        AvroSchema::Union(union) => {
            let variants = union.variants();
            let has_null = variants
                .iter()
                .any(|schema| matches!(schema, AvroSchema::Null));
            let non_null = variants
                .iter()
                .filter(|schema| !matches!(schema, AvroSchema::Null))
                .collect::<Vec<_>>();
            let plan = match non_null.as_slice() {
                [] => ValuePlan::Null,
                [only] => plan_value(only, names, column, depth, stack, path)?,
                _ => {
                    ValuePlan::UnionText(
                        variants
                            .iter()
                            .map(|variant| plan_value(variant, names, column, depth, stack, path))
                            .collect::<Result<Vec<_>, _>>()?,
                    )
                }
            };
            if has_null && non_null.len() == 1 && !matches!(&plan, ValuePlan::Null) {
                let null_index = variants
                    .iter()
                    .position(|schema| matches!(schema, AvroSchema::Null))
                    .expect("has_null was measured above");
                let value_index = variants
                    .iter()
                    .position(|schema| !matches!(schema, AvroSchema::Null))
                    .expect("one non-null branch was measured above");
                Ok(ValuePlan::Nullable {
                    value: Box::new(plan),
                    null_index,
                    value_index,
                })
            } else {
                Ok(plan)
            }
        }
        AvroSchema::Array(array) => {
            ensure_depth(column, depth)?;
            Ok(ValuePlan::List(Box::new(plan_value(
                &array.items,
                names,
                column,
                depth + 1,
                stack,
                path,
            )?)))
        }
        AvroSchema::Map(map) => {
            ensure_depth(column, depth)?;
            Ok(ValuePlan::Map(Box::new(plan_value(
                &map.types,
                names,
                column,
                depth + 1,
                stack,
                path,
            )?)))
        }
        AvroSchema::Record(record) => {
            ensure_depth(column, depth)?;
            #[cfg(test)]
            super::schema::charge(record.name.fullname(None).len());
            stack.push(record.name.fullname(None));
            let fields = record
                .fields
                .iter()
                .map(|field| {
                    Ok(FieldPlan {
                        name: field.name.clone(),
                        value: plan_value(&field.schema, names, column, depth + 1, stack, path)?,
                    })
                })
                .collect::<Result<Vec<_>, IqlebError>>();
            stack.pop();
            let fields = fields?;
            Ok(ValuePlan::Struct(fields))
        }
        AvroSchema::Ref { name } => {
            ensure_not_recursive(name, stack, path)?;
            let resolved = names
                .get(name)
                .copied()
                .ok_or_else(|| invalid(path, format!("unresolved schema reference '{name}'")))?;
            plan_value(resolved, names, column, depth, stack, path)
        }
    }
}

fn leaf_change(schema: &AvroSchema) -> Option<(ChangeClass, String)> {
    use ChangeClass::{DecimalText, Type, Value};
    let (class, text) = match schema {
        AvroSchema::Float => (Type, "float32 -> float64"),
        AvroSchema::TimestampMillis => (Value, "timestamp-millis -> naive (UTC instants)"),
        AvroSchema::TimestampMicros => (Value, "timestamp-micros -> naive (UTC instants)"),
        AvroSchema::TimestampNanos => (
            Value,
            "timestamp-nanos -> naive us (UTC instants, truncated)",
        ),
        AvroSchema::LocalTimestampNanos => (Value, "local-timestamp-nanos ns -> us (truncated)"),
        AvroSchema::TimeMillis => (Type, "time-millis -> text"),
        AvroSchema::TimeMicros => (Type, "time-micros -> text"),
        AvroSchema::Duration(_) => (Type, "duration -> ISO 8601 text"),
        AvroSchema::Decimal(decimal) => {
            let text = format!("decimal({}, {}) -> text", decimal.precision, decimal.scale);
            return Some((DecimalText, text));
        }
        _ => return None,
    };
    Some((class, text.to_string()))
}

fn collect_changes(
    schema: &AvroSchema,
    names: &NamesRef<'_>,
    changes: &mut Vec<(ChangeClass, String)>,
    seen: &mut HashSet<String>,
    nested: &mut bool,
) {
    match schema {
        AvroSchema::Array(array) => {
            *nested = true;
            collect_changes(&array.items, names, changes, seen, nested);
        }
        AvroSchema::Map(map) => {
            *nested = true;
            collect_changes(&map.types, names, changes, seen, nested);
        }
        AvroSchema::Record(record) => {
            *nested = true;
            for field in &record.fields {
                collect_changes(&field.schema, names, changes, seen, nested);
            }
        }
        AvroSchema::Union(union) => {
            for variant in union.variants() {
                collect_changes(variant, names, changes, seen, nested);
            }
        }
        AvroSchema::Ref { name } => {
            if let Some(resolved) = names.get(name) {
                collect_changes(resolved, names, changes, seen, nested);
            }
        }
        leaf => {
            if let Some(change) = leaf_change(leaf) {
                #[cfg(test)]
                CHANGE_STEPS.with(|steps| steps.set(steps.get() + 1));
                if seen.insert(change.1.clone()) {
                    changes.push(change);
                }
            }
        }
    }
}

pub(super) fn column_change(
    name: &str,
    schema: &AvroSchema,
    names: &NamesRef<'_>,
) -> Vec<ColumnChange> {
    let (mut changes, mut seen, mut nested) = (Vec::new(), HashSet::new(), false);
    collect_changes(schema, names, &mut changes, &mut seen, &mut nested);
    leaf_changes(name, changes, nested)
}

pub(super) fn order_of(plan: &ValuePlan) -> Order {
    match plan {
        ValuePlan::String(StringMode::Decimal { .. }) => Order::Decimal,
        ValuePlan::Nullable { value, .. } => order_of(value),
        _ => Order::Natural,
    }
}
