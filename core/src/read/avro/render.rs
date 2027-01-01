use super::estimate::{decimal_digit_bound, estimate_value_bytes};
use super::normalize::{BinaryEncoding, NormalizedValue};
use super::plan::{StringMode, ValuePlan};
use super::temporal::{ensure_value_depth, format_date, format_time, format_timestamp, refuse};
use super::value::{sorted_entries, unwrap_union, value_kind};
use super::MAX_AVRO_ALLOCATION_BYTES;
use apache_avro::types::Value;
use apache_avro::Uuid;
use arrow::array::Float64Array;
use arrow::util::display::array_value_to_string;
use num_bigint::BigInt;

pub(super) fn timestamp_micros(value: &Value) -> Result<i64, String> {
    match value {
        Value::TimestampMillis(millis) | Value::LocalTimestampMillis(millis) => millis
            .checked_mul(1_000)
            .ok_or_else(|| refuse(value_kind(value), *millis)),
        Value::TimestampMicros(value) | Value::LocalTimestampMicros(value) => Ok(*value),
        Value::TimestampNanos(value) | Value::LocalTimestampNanos(value) => Ok(*value / 1_000),
        Value::Long(value) => Ok(*value),
        other => Err(format!(
            "expected Avro timestamp, found {}",
            value_kind(other)
        )),
    }
}

pub(super) fn render_text(value: &Value, mode: StringMode, depth: u32) -> Result<String, String> {
    match mode {
        StringMode::Native => Ok(match value {
            Value::String(value) | Value::Enum(_, value) => value.clone(),
            Value::Uuid(value) => value.to_string(),
            other => natural_text(other, depth)?,
        }),
        StringMode::Uuid => match value {
            Value::String(text) => {
                Ok(Uuid::parse_str(text).map_or_else(|_| text.clone(), |uuid| uuid.to_string()))
            }
            other => render_text(other, StringMode::Native, depth),
        },
        StringMode::Decimal { scale } => Ok(match value {
            Value::Decimal(value) => decimal_text(value, scale)?,
            Value::BigDecimal(_) => {
                return Err("Avro big-decimal is not supported safely".to_string());
            }
            other => natural_text(other, depth)?,
        }),
        StringMode::Time => Ok(match value {
            Value::TimeMillis(value) => format_time(i64::from(*value), 1_000)?,
            Value::TimeMicros(value) => format_time(*value, 1_000_000)?,
            other => natural_text(other, depth)?,
        }),
        StringMode::Render => natural_text(value, depth),
    }
}

pub(super) fn render_planned_text(
    value: &Value,
    plan: &ValuePlan,
    depth: u32,
) -> Result<String, String> {
    let value = unwrap_union(value);
    match plan {
        ValuePlan::Null => Err("cannot render a non-null value with a null plan".to_string()),
        ValuePlan::Integer | ValuePlan::Float | ValuePlan::Boolean => natural_text(value, depth),
        ValuePlan::String(mode) => render_text(value, *mode, depth),
        ValuePlan::Binary | ValuePlan::FixedSizeBinary(_) => match value {
            Value::Bytes(bytes) | Value::Fixed(_, bytes) => BinaryEncoding::Base64.encode(bytes),
            other => Err(format!(
                "expected Avro bytes/fixed, found {}",
                value_kind(other)
            )),
        },
        ValuePlan::Date => match value {
            Value::Date(value) | Value::Int(value) => format_date(*value),
            other => Err(format!("expected Avro date, found {}", value_kind(other))),
        },
        ValuePlan::Timestamp => timestamp_micros(value).and_then(format_timestamp),
        ValuePlan::List(_) | ValuePlan::Map(_) | ValuePlan::Struct(_) => {
            let estimated = estimate_value_bytes(value, depth).saturating_mul(6);
            ensure_render_budget(estimated, "nested union value")?;
            let rendered = serde_json::to_string(&NormalizedValue {
                value,
                plan,
                depth,
                binary_encoding: BinaryEncoding::Base64,
                text_leaves: true,
            })
            .map_err(|error| error.to_string())?;
            ensure_render_budget(rendered.len(), "nested union value")?;
            Ok(rendered)
        }
        ValuePlan::Nullable { .. } | ValuePlan::UnionText(_) => {
            let rendered = serde_json::to_value(NormalizedValue {
                value,
                plan,
                depth,
                binary_encoding: BinaryEncoding::Base64,
                text_leaves: true,
            })
            .map_err(|error| error.to_string())?;
            match rendered {
                serde_json::Value::String(value) => Ok(value),
                serde_json::Value::Null => Err("nested union selected null".to_string()),
                value => {
                    let rendered = value.to_string();
                    ensure_render_budget(rendered.len(), "nested union value")?;
                    Ok(rendered)
                }
            }
        }
    }
}

fn decimal_text(value: &apache_avro::Decimal, scale: usize) -> Result<String, String> {
    ensure_render_budget(decimal_digit_bound(value, scale), "decimal text fallback")?;
    let unscaled: BigInt = value.clone().into();
    scaled_decimal(&unscaled.to_string(), scale)
}

pub(super) fn ensure_render_budget(estimated: usize, label: &str) -> Result<(), String> {
    if estimated > MAX_AVRO_ALLOCATION_BYTES {
        Err(format!(
            "{label} expands past Iqleb's {MAX_AVRO_ALLOCATION_BYTES}-byte Avro value limit"
        ))
    } else {
        Ok(())
    }
}

fn float_text(value: f64) -> Result<String, String> {
    array_value_to_string(&Float64Array::from(vec![value]), 0).map_err(|error| error.to_string())
}

fn natural_text(value: &Value, depth: u32) -> Result<String, String> {
    let value = unwrap_union(value);
    Ok(match value {
        Value::Null => String::new(),
        Value::Boolean(value) => value.to_string(),
        Value::Int(value) => value.to_string(),
        Value::Long(value) => value.to_string(),
        Value::Float(value) => float_text(f64::from(*value))?,
        Value::Double(value) => float_text(*value)?,
        Value::Bytes(value) | Value::Fixed(_, value) => BinaryEncoding::Base64.encode(value)?,
        Value::String(value) | Value::Enum(_, value) => value.clone(),
        Value::Date(value) => format_date(*value)?,
        Value::Decimal(value) => decimal_text(value, 0)?,
        Value::BigDecimal(_) => {
            return Err("Avro big-decimal is not supported safely".to_string());
        }
        Value::TimeMillis(value) => format_time(i64::from(*value), 1_000)?,
        Value::TimeMicros(value) => format_time(*value, 1_000_000)?,
        Value::TimestampMillis(_)
        | Value::LocalTimestampMillis(_)
        | Value::TimestampMicros(_)
        | Value::LocalTimestampMicros(_)
        | Value::TimestampNanos(_)
        | Value::LocalTimestampNanos(_) => format_timestamp(timestamp_micros(value)?)?,
        Value::Duration(value) => crate::interval::iso_8601_months_days_millis(
            value.months().into(),
            value.days().into(),
            value.millis().into(),
        ),
        Value::Uuid(value) => value.to_string(),
        Value::Array(_) | Value::Map(_) | Value::Record(_) => {
            ensure_value_depth(depth)?;
            ensure_render_budget(
                estimate_value_bytes(value, depth).saturating_mul(6),
                "nested text fallback",
            )?;
            let rendered = serde_json::to_string(&natural_json(value, depth + 1)?)
                .map_err(|error| error.to_string())?;
            ensure_render_budget(rendered.len(), "nested text fallback")?;
            rendered
        }
        Value::Union(_, _) => unreachable!("unwrapped above"),
    })
}

fn natural_json(value: &Value, depth: u32) -> Result<serde_json::Value, String> {
    ensure_value_depth(depth)?;
    let value = unwrap_union(value);
    Ok(match value {
        Value::Null => serde_json::Value::Null,
        Value::Boolean(value) => serde_json::Value::Bool(*value),
        Value::Int(value) => serde_json::json!(*value),
        Value::Long(value) => serde_json::json!(*value),
        Value::Float(value) => finite_json(f64::from(*value)),
        Value::Double(value) => finite_json(*value),
        Value::Bytes(value) | Value::Fixed(_, value) => {
            serde_json::Value::String(BinaryEncoding::Base64.encode(value)?)
        }
        Value::String(value) | Value::Enum(_, value) => serde_json::Value::String(value.clone()),
        Value::Array(values) => serde_json::Value::Array(
            values
                .iter()
                .map(|value| natural_json(value, depth + 1))
                .collect::<Result<Vec<_>, _>>()?,
        ),
        Value::Map(values) => serde_json::Value::Object(
            sorted_entries(values)
                .into_iter()
                .map(|(key, value)| Ok((key.clone(), natural_json(value, depth + 1)?)))
                .collect::<Result<serde_json::Map<_, _>, String>>()?,
        ),
        Value::Record(values) => serde_json::Value::Object(
            values
                .iter()
                .map(|(key, value)| Ok((key.clone(), natural_json(value, depth + 1)?)))
                .collect::<Result<serde_json::Map<_, _>, String>>()?,
        ),
        other => serde_json::Value::String(natural_text(other, depth + 1)?),
    })
}

fn finite_json(value: f64) -> serde_json::Value {
    serde_json::Number::from_f64(value).map_or_else(
        || serde_json::Value::String(value.to_string()),
        serde_json::Value::Number,
    )
}

pub(super) fn scaled_decimal(unscaled: &str, scale: usize) -> Result<String, String> {
    if scale == 0 {
        ensure_render_budget(unscaled.len(), "decimal text fallback")?;
        return Ok(unscaled.to_string());
    }
    let (sign, digits) = unscaled
        .strip_prefix('-')
        .map_or(("", unscaled), |digits| ("-", digits));
    let rendered_len = if digits.len() <= scale {
        sign.len().saturating_add(2).saturating_add(scale)
    } else {
        sign.len().saturating_add(digits.len()).saturating_add(1)
    };
    ensure_render_budget(rendered_len, "decimal text fallback")?;
    Ok(if digits.len() <= scale {
        format!(
            "{sign}0.{}{digits}",
            "0".repeat((scale - digits.len()).min(MAX_AVRO_ALLOCATION_BYTES))
        )
    } else {
        let split = digits.len() - scale;
        format!("{sign}{}.{}", &digits[..split], &digits[split..])
    })
}
