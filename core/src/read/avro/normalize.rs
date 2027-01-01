use super::plan::{FieldPlan, StringMode, ValuePlan};
use super::render::{ensure_render_budget, render_planned_text, render_text, timestamp_micros};
use super::temporal::{ensure_value_depth, format_date, format_timestamp, tag_refusal_column};
use super::value::{record_field, sorted_entries, unwrap_union, value_kind};
use apache_avro::types::Value;
use serde::ser::{Error as _, SerializeMap, SerializeSeq};
use serde::{Serialize, Serializer};

const MAX_PREALLOCATED_HEX_BYTES: usize = 1 << 20;

pub(super) struct NormalizedRecord<'a> {
    pub(super) value: &'a Value,
    pub(super) fields: &'a [FieldPlan],
}

impl Serialize for NormalizedRecord<'_> {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        let Value::Record(values) = unwrap_union(self.value) else {
            return Err(S::Error::custom("top-level Avro value is not a record"));
        };
        let mut map = serializer.serialize_map(Some(self.fields.len()))?;
        for (index, field) in self.fields.iter().enumerate() {
            let value = record_field(values, &field.name, index).ok_or_else(|| {
                S::Error::custom(format!("record is missing field '{}'", field.name))
            })?;
            map.serialize_entry(
                &field.name,
                &NormalizedValue {
                    value,
                    plan: &field.value,
                    depth: 0,
                    binary_encoding: BinaryEncoding::Hex,
                    text_leaves: false,
                },
            )
            .inspect_err(|_| tag_refusal_column(&field.name))?;
        }
        map.end()
    }
}

pub(super) struct NormalizedValue<'a> {
    pub(super) value: &'a Value,
    pub(super) plan: &'a ValuePlan,
    pub(super) depth: u32,
    pub(super) binary_encoding: BinaryEncoding,
    pub(super) text_leaves: bool,
}

#[derive(Clone, Copy)]
pub(super) enum BinaryEncoding {
    Hex,
    Base64,
}

impl BinaryEncoding {
    pub(super) fn encode(self, bytes: &[u8]) -> Result<String, String> {
        ensure_render_budget(binary_text_bound(bytes.len()), "binary text encoding")?;
        match self {
            Self::Hex => {
                const HEX: &[u8; 16] = b"0123456789abcdef";
                let mut encoded =
                    String::with_capacity((bytes.len() * 2).min(MAX_PREALLOCATED_HEX_BYTES));
                for byte in bytes {
                    encoded.push(HEX[(byte >> 4) as usize] as char);
                    encoded.push(HEX[(byte & 15) as usize] as char);
                }
                Ok(encoded)
            }
            Self::Base64 => Ok(crate::binary::encode(bytes)),
        }
    }
}

pub(super) fn binary_text_bound(bytes: usize) -> usize {
    bytes
        .saturating_mul(3)
        .saturating_add(crate::binary::BASE64_PREFIX.len())
}

impl Serialize for NormalizedValue<'_> {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        match self.plan {
            ValuePlan::Null => {
                return if matches!(unwrap_union(self.value), Value::Null) {
                    serializer.serialize_none()
                } else {
                    Err(S::Error::custom(format!(
                        "expected Avro null, found {}",
                        value_kind(unwrap_union(self.value))
                    )))
                };
            }
            ValuePlan::Nullable {
                value: value_plan,
                null_index,
                value_index,
            } => {
                let Value::Union(index, inner) = self.value else {
                    return Err(S::Error::custom("expected nullable Avro union"));
                };
                let index = *index as usize;
                if index == *null_index {
                    return if matches!(unwrap_union(inner), Value::Null) {
                        serializer.serialize_none()
                    } else {
                        Err(S::Error::custom("Avro null-union branch held a value"))
                    };
                }
                if index != *value_index || matches!(unwrap_union(inner), Value::Null) {
                    return Err(S::Error::custom(
                        "Avro nullable union selected an invalid or truncated value branch",
                    ));
                }
                return NormalizedValue {
                    value: inner,
                    plan: value_plan,
                    depth: self.depth,
                    binary_encoding: self.binary_encoding,
                    text_leaves: self.text_leaves,
                }
                .serialize(serializer);
            }
            ValuePlan::UnionText(branches) => {
                let Value::Union(index, inner) = self.value else {
                    return Err(S::Error::custom("expected Avro union"));
                };
                let branch = branches
                    .get(*index as usize)
                    .ok_or_else(|| S::Error::custom("Avro union index is out of range"))?;
                if matches!(branch, ValuePlan::Null) {
                    return if matches!(unwrap_union(inner), Value::Null) {
                        serializer.serialize_none()
                    } else {
                        Err(S::Error::custom("Avro null-union branch held a value"))
                    };
                }
                if matches!(unwrap_union(inner), Value::Null) {
                    return Err(S::Error::custom(
                        "Avro union value ended before its selected branch",
                    ));
                }
                let rendered =
                    render_planned_text(inner, branch, self.depth).map_err(S::Error::custom)?;
                let rendered = if matches!(
                    branch,
                    ValuePlan::String(StringMode::Native | StringMode::Uuid)
                ) && branches.iter().any(|branch| {
                    matches!(branch, ValuePlan::Binary | ValuePlan::FixedSizeBinary(_))
                }) {
                    crate::binary::escape_mixed_text(&rendered)
                } else {
                    rendered
                };
                return serializer.serialize_str(&rendered);
            }
            _ => {}
        }

        let value = unwrap_union(self.value);
        if matches!(value, Value::Null) {
            return Err(S::Error::custom(
                "required Avro value is null or ended unexpectedly",
            ));
        }
        match self.plan {
            ValuePlan::Null | ValuePlan::Nullable { .. } | ValuePlan::UnionText(_) => {
                unreachable!("handled before unwrapping the value")
            }
            ValuePlan::Integer => match value {
                Value::Int(value) => serializer.serialize_i64(i64::from(*value)),
                Value::Long(value) => serializer.serialize_i64(*value),
                other => Err(S::Error::custom(format!(
                    "expected Avro int/long, found {}",
                    value_kind(other)
                ))),
            },
            ValuePlan::Float => match value {
                Value::Float(value) => {
                    serialize_float(serializer, f64::from(*value), self.text_leaves)
                }
                Value::Double(value) => serialize_float(serializer, *value, self.text_leaves),
                other => Err(S::Error::custom(format!(
                    "expected Avro float/double, found {}",
                    value_kind(other)
                ))),
            },
            ValuePlan::String(mode) => serializer
                .serialize_str(&render_text(value, *mode, self.depth).map_err(S::Error::custom)?),
            ValuePlan::Binary | ValuePlan::FixedSizeBinary(_) => match value {
                Value::Bytes(bytes) | Value::Fixed(_, bytes) => serializer.serialize_str(
                    &self
                        .binary_encoding
                        .encode(bytes)
                        .map_err(S::Error::custom)?,
                ),
                other => Err(S::Error::custom(format!(
                    "expected Avro bytes/fixed, found {}",
                    value_kind(other)
                ))),
            },
            ValuePlan::Boolean => match value {
                Value::Boolean(value) => serializer.serialize_bool(*value),
                other => Err(S::Error::custom(format!(
                    "expected Avro boolean, found {}",
                    value_kind(other)
                ))),
            },
            ValuePlan::Date => match value {
                Value::Date(value) | Value::Int(value) if self.text_leaves => {
                    serializer.serialize_str(&format_date(*value).map_err(S::Error::custom)?)
                }
                Value::Date(value) | Value::Int(value) => serializer.serialize_i32(*value),
                other => Err(S::Error::custom(format!(
                    "expected Avro date, found {}",
                    value_kind(other)
                ))),
            },
            ValuePlan::Timestamp => {
                let micros = timestamp_micros(value).map_err(S::Error::custom)?;
                if self.text_leaves {
                    serializer.serialize_str(&format_timestamp(micros).map_err(S::Error::custom)?)
                } else {
                    serializer.serialize_i64(micros)
                }
            }
            ValuePlan::List(item) => {
                ensure_value_depth(self.depth).map_err(S::Error::custom)?;
                let Value::Array(values) = value else {
                    return Err(S::Error::custom(format!(
                        "expected Avro array, found {}",
                        value_kind(value)
                    )));
                };
                let mut seq = serializer.serialize_seq(Some(values.len()))?;
                for value in values {
                    seq.serialize_element(&NormalizedValue {
                        value,
                        plan: item,
                        depth: self.depth + 1,
                        binary_encoding: self.binary_encoding,
                        text_leaves: self.text_leaves,
                    })?;
                }
                seq.end()
            }
            ValuePlan::Map(value_plan) => {
                ensure_value_depth(self.depth).map_err(S::Error::custom)?;
                let Value::Map(values) = value else {
                    return Err(S::Error::custom(format!(
                        "expected Avro map, found {}",
                        value_kind(value)
                    )));
                };
                let mut map = serializer.serialize_map(Some(values.len()))?;
                for (key, value) in sorted_entries(values) {
                    map.serialize_entry(
                        key,
                        &NormalizedValue {
                            value,
                            plan: value_plan,
                            depth: self.depth + 1,
                            binary_encoding: self.binary_encoding,
                            text_leaves: self.text_leaves,
                        },
                    )?;
                }
                map.end()
            }
            ValuePlan::Struct(fields) => {
                ensure_value_depth(self.depth).map_err(S::Error::custom)?;
                let Value::Record(values) = value else {
                    return Err(S::Error::custom(format!(
                        "expected Avro record, found {}",
                        value_kind(value)
                    )));
                };
                let mut map = serializer.serialize_map(Some(fields.len()))?;
                for (index, field) in fields.iter().enumerate() {
                    let value = record_field(values, &field.name, index).ok_or_else(|| {
                        S::Error::custom(format!("record is missing field '{}'", field.name))
                    })?;
                    map.serialize_entry(
                        &field.name,
                        &NormalizedValue {
                            value,
                            plan: &field.value,
                            depth: self.depth + 1,
                            binary_encoding: self.binary_encoding,
                            text_leaves: self.text_leaves,
                        },
                    )?;
                }
                map.end()
            }
        }
    }
}

fn serialize_float<S: Serializer>(
    serializer: S,
    value: f64,
    text_leaves: bool,
) -> Result<S::Ok, S::Error> {
    if text_leaves && !value.is_finite() {
        serializer.serialize_str(&value.to_string())
    } else {
        serializer.serialize_f64(value)
    }
}
