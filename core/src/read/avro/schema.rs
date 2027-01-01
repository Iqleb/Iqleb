use super::errors::invalid;
use super::MAX_AVRO_ALLOCATION_BYTES;
use crate::IqlebError;
use apache_avro::schema::{InnerDecimalSchema, Name, NamesRef, Schema as AvroSchema, UuidSchema};
use apache_avro::types::Value;
use std::path::Path;

#[cfg(test)]
thread_local! {
    pub(super) static STEPS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
pub(super) fn charge(steps: usize) {
    STEPS.with(|total| total.set(total.get() + steps as u64 + 1));
}

pub(super) fn validate_schema_resources(
    schema: &AvroSchema,
    names: &NamesRef<'_>,
    column: &str,
    depth: u32,
    stack: &mut Vec<String>,
    path: &Path,
) -> Result<(), IqlebError> {
    #[cfg(test)]
    charge(0);
    match schema {
        AvroSchema::Fixed(fixed) => ensure_fixed_size(fixed.size, column, path),
        AvroSchema::Decimal(decimal) => {
            if decimal.precision.saturating_add(3) > MAX_AVRO_ALLOCATION_BYTES {
                return Err(invalid(
                    path,
                    format!(
                        "column '{column}' declares decimal precision {}, above Iqleb's bounded text limit",
                        decimal.precision
                    ),
                ));
            }
            if let InnerDecimalSchema::Fixed(fixed) = &decimal.inner {
                ensure_fixed_size(fixed.size, column, path)?;
            }
            Ok(())
        }
        AvroSchema::BigDecimal => Err(invalid(
            path,
            format!(
                "column '{column}' uses Avro big-decimal, whose exponent can expand without a safe text bound"
            ),
        )),
        AvroSchema::Uuid(UuidSchema::Fixed(fixed)) => {
            ensure_fixed_size(fixed.size, column, path)
        }
        AvroSchema::Duration(fixed) => ensure_fixed_size(fixed.size, column, path),
        AvroSchema::Array(array) => {
            ensure_depth(column, depth)?;
            validate_schema_resources(&array.items, names, column, depth + 1, stack, path)
        }
        AvroSchema::Map(map) => {
            ensure_depth(column, depth)?;
            validate_schema_resources(&map.types, names, column, depth + 1, stack, path)
        }
        AvroSchema::Record(record) => {
            ensure_depth(column, depth)?;
            let row_shape_bytes = record.fields.iter().fold(0usize, |sum, field| {
                sum.saturating_add(std::mem::size_of::<(String, Value)>())
                    .saturating_add(field.name.len())
            });
            if row_shape_bytes > MAX_AVRO_ALLOCATION_BYTES {
                return Err(invalid(
                    path,
                    format!(
                        "record '{}' has too many fields to decode within Iqleb's {}-byte value limit",
                        record.name, MAX_AVRO_ALLOCATION_BYTES
                    ),
                ));
            }
            stack.push(record.name.fullname(None));
            let result = record.fields.iter().try_for_each(|field| {
                validate_schema_resources(&field.schema, names, &field.name, depth + 1, stack, path)
            });
            stack.pop();
            result
        }
        AvroSchema::Enum(enumeration) => {
            #[cfg(test)]
            charge(enumeration.symbols.len());
            let symbol_bytes = enumeration.symbols.iter().fold(0usize, |sum, symbol| {
                sum.saturating_add(std::mem::size_of::<String>())
                    .saturating_add(symbol.len())
            });
            if symbol_bytes > MAX_AVRO_ALLOCATION_BYTES {
                Err(invalid(
                    path,
                    format!(
                        "enum '{}' exceeds Iqleb's {}-byte schema limit",
                        enumeration.name, MAX_AVRO_ALLOCATION_BYTES
                    ),
                ))
            } else {
                Ok(())
            }
        }
        AvroSchema::Union(union) => {
            for variant in union.variants() {
                validate_schema_resources(variant, names, column, depth, stack, path)?;
            }
            Ok(())
        }
        AvroSchema::Ref { name } => {
            ensure_not_recursive(name, stack, path)?;
            let resolved = names
                .get(name)
                .copied()
                .ok_or_else(|| invalid(path, format!("unresolved schema reference '{name}'")))?;
            if matches!(resolved, AvroSchema::Enum(_)) {
                return Ok(());
            }
            validate_schema_resources(resolved, names, column, depth, stack, path)
        }
        AvroSchema::Null
        | AvroSchema::Boolean
        | AvroSchema::Int
        | AvroSchema::Long
        | AvroSchema::Float
        | AvroSchema::Double
        | AvroSchema::Bytes
        | AvroSchema::String
        | AvroSchema::Date
        | AvroSchema::TimeMillis
        | AvroSchema::TimeMicros
        | AvroSchema::TimestampMillis
        | AvroSchema::TimestampMicros
        | AvroSchema::TimestampNanos
        | AvroSchema::LocalTimestampMillis
        | AvroSchema::LocalTimestampMicros
        | AvroSchema::LocalTimestampNanos
        | AvroSchema::Uuid(UuidSchema::Bytes | UuidSchema::String) => Ok(()),
    }
}

fn ensure_fixed_size(size: usize, column: &str, path: &Path) -> Result<(), IqlebError> {
    if size > MAX_AVRO_ALLOCATION_BYTES {
        Err(invalid(
            path,
            format!(
                "column '{column}' declares a {size}-byte fixed value, above Iqleb's {}-byte allocation limit",
                MAX_AVRO_ALLOCATION_BYTES
            ),
        ))
    } else {
        Ok(())
    }
}

pub(super) fn ensure_not_recursive(
    name: &Name,
    stack: &[String],
    path: &Path,
) -> Result<(), IqlebError> {
    let full = name.fullname(None);
    #[cfg(test)]
    charge(full.len());
    if stack.contains(&full) {
        return Err(invalid(
            path,
            format!("Avro schema '{full}' refers to itself; recursive schemas aren't supported"),
        ));
    }
    Ok(())
}

pub(super) fn ensure_depth(column: &str, depth: u32) -> Result<(), IqlebError> {
    if depth >= crate::nested::MAX_NESTED_DEPTH {
        Err(IqlebError::SchemaTooDeep {
            column: column.to_string(),
            limit: crate::nested::MAX_NESTED_DEPTH,
        })
    } else {
        Ok(())
    }
}

#[cfg(test)]
mod tests;
