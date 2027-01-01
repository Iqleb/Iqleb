use apache_avro::types::Value;
use std::collections::HashMap;

pub(super) fn unwrap_union(mut value: &Value) -> &Value {
    while let Value::Union(_, inner) = value {
        value = inner;
    }
    value
}

pub(super) fn record_field<'a>(
    values: &'a [(String, Value)],
    name: &str,
    index: usize,
) -> Option<&'a Value> {
    values
        .get(index)
        .filter(|(candidate, _)| candidate == name)
        .map(|(_, value)| value)
        .or_else(|| {
            values
                .iter()
                .find(|(candidate, _)| candidate == name)
                .map(|(_, value)| value)
        })
}

pub(super) fn sorted_entries(values: &HashMap<String, Value>) -> Vec<(&String, &Value)> {
    let mut entries: Vec<_> = values.iter().collect();
    entries.sort_unstable_by(|left, right| left.0.cmp(right.0));
    entries
}

pub(super) fn value_kind(value: &Value) -> &'static str {
    match value {
        Value::Null => "null",
        Value::Boolean(_) => "boolean",
        Value::Int(_) => "int",
        Value::Long(_) => "long",
        Value::Float(_) => "float",
        Value::Double(_) => "double",
        Value::Bytes(_) => "bytes",
        Value::String(_) => "string",
        Value::Fixed(_, _) => "fixed",
        Value::Enum(_, _) => "enum",
        Value::Union(_, _) => "union",
        Value::Array(_) => "array",
        Value::Map(_) => "map",
        Value::Record(_) => "record",
        Value::Date(_) => "date",
        Value::Decimal(_) => "decimal",
        Value::BigDecimal(_) => "big-decimal",
        Value::TimeMillis(_) => "time-millis",
        Value::TimeMicros(_) => "time-micros",
        Value::TimestampMillis(_) => "timestamp-millis",
        Value::TimestampMicros(_) => "timestamp-micros",
        Value::TimestampNanos(_) => "timestamp-nanos",
        Value::LocalTimestampMillis(_) => "local-timestamp-millis",
        Value::LocalTimestampMicros(_) => "local-timestamp-micros",
        Value::LocalTimestampNanos(_) => "local-timestamp-nanos",
        Value::Duration(_) => "duration",
        Value::Uuid(_) => "uuid",
    }
}
