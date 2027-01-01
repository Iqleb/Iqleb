use crate::format::InputFormat;
use arrow::datatypes::{DataType, Fields, TimeUnit};
use serde::Serialize;
use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
pub enum UiType {
    Integer,
    Float,
    String,
    Boolean,
    Timestamp,
    Date,
    Binary,
    Nested,
}

impl UiType {
    pub fn arrow_type(self) -> DataType {
        match self {
            UiType::Integer => DataType::Int64,
            UiType::Float => DataType::Float64,
            UiType::String | UiType::Nested => DataType::Utf8,
            UiType::Boolean => DataType::Boolean,
            UiType::Timestamp => DataType::Timestamp(TimeUnit::Microsecond, None),
            UiType::Date => DataType::Date32,
            UiType::Binary => DataType::Binary,
        }
    }

    pub fn from_arrow(dt: &DataType) -> Option<Self> {
        match dt {
            DataType::Int64 | DataType::UInt64 => Some(UiType::Integer),
            DataType::Float64 => Some(UiType::Float),
            DataType::Utf8 => Some(UiType::String),
            DataType::Boolean => Some(UiType::Boolean),
            DataType::Timestamp(TimeUnit::Microsecond, None) => Some(UiType::Timestamp),
            DataType::Date32 => Some(UiType::Date),
            other if crate::binary::is_binary(other) => Some(UiType::Binary),
            other if crate::nested::is_nested(other) => Some(UiType::Nested),
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            UiType::Integer => "integer",
            UiType::Float => "float",
            UiType::String => "string",
            UiType::Boolean => "boolean",
            UiType::Timestamp => "timestamp",
            UiType::Date => "date",
            UiType::Binary => "binary",
            UiType::Nested => "nested",
        }
    }
}

impl fmt::Display for UiType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ColKind {
    Unknown,
    Integer,
    WideInteger,
    Float,
    Boolean,
    Date,
    Timestamp,
    Binary,
    Str,
    Nested,
}

pub(crate) const MAX_EXACT_FLOAT_INTEGER: u64 = 1 << 53;

impl ColKind {
    pub(crate) fn of_integer(value: i64) -> ColKind {
        if value.unsigned_abs() > MAX_EXACT_FLOAT_INTEGER {
            ColKind::WideInteger
        } else {
            ColKind::Integer
        }
    }

    pub(crate) fn merge(self, other: ColKind) -> ColKind {
        use ColKind::*;
        match (self, other) {
            (Unknown, x) | (x, Unknown) => x,
            (a, b) if a == b => a,
            (Integer, WideInteger) | (WideInteger, Integer) => WideInteger,
            (Integer, Float) | (Float, Integer) => Float,
            (Date, Timestamp) | (Timestamp, Date) => Timestamp,
            _ => Str,
        }
    }

    pub(crate) fn to_ui(self) -> UiType {
        match self {
            ColKind::Unknown | ColKind::Str => UiType::String,
            ColKind::Integer | ColKind::WideInteger => UiType::Integer,
            ColKind::Float => UiType::Float,
            ColKind::Boolean => UiType::Boolean,
            ColKind::Date => UiType::Date,
            ColKind::Timestamp => UiType::Timestamp,
            ColKind::Binary => UiType::Binary,
            ColKind::Nested => UiType::Nested,
        }
    }
}

pub(crate) fn check_duplicate_columns<'a>(
    names: impl IntoIterator<Item = &'a str>,
) -> Result<(), crate::IqlebError> {
    let mut seen = std::collections::HashSet::new();
    for name in names {
        if !seen.insert(name) {
            return Err(crate::IqlebError::DuplicateColumn {
                name: name.to_string(),
                format: None,
            });
        }
    }
    Ok(())
}

pub(crate) fn check_duplicate_fields(
    fields: &Fields,
    format: InputFormat,
) -> Result<(), crate::IqlebError> {
    check_fields(fields, &mut Vec::new(), 0).map_err(|error| match error {
        crate::IqlebError::DuplicateColumn { name, .. } => crate::IqlebError::DuplicateColumn {
            name,
            format: Some(format),
        },
        other => other,
    })
}

#[cfg(test)]
thread_local! {
    static STEPS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
fn step(units: usize) {
    STEPS.with(|steps| steps.set(steps.get() + units as u64));
}

#[cfg(test)]
pub(crate) fn duplicate_field_steps(fields: &Fields) -> u64 {
    STEPS.with(|steps| steps.set(0));
    let _ = check_duplicate_fields(fields, InputFormat::Arrow);
    STEPS.with(|steps| steps.get())
}

fn check_fields<'a>(
    fields: &'a Fields,
    path: &mut Vec<&'a str>,
    depth: u32,
) -> Result<(), crate::IqlebError> {
    let mut seen = std::collections::HashSet::new();
    for field in fields {
        #[cfg(test)]
        step(1);
        if !seen.insert(field.name().as_str()) {
            return Err(crate::IqlebError::DuplicateColumn {
                name: qualified(path, field.name()),
                format: None,
            });
        }
    }
    for field in fields {
        path.push(field.name());
        let checked = check_type(field.data_type(), path, depth);
        path.pop();
        checked?;
    }
    Ok(())
}

fn check_type<'a>(
    dt: &'a DataType,
    path: &mut Vec<&'a str>,
    depth: u32,
) -> Result<(), crate::IqlebError> {
    if depth >= crate::nested::MAX_NESTED_DEPTH {
        return Ok(());
    }
    match dt {
        DataType::Struct(fields) => check_fields(fields, path, depth + 1),
        DataType::List(f)
        | DataType::LargeList(f)
        | DataType::FixedSizeList(f, _)
        | DataType::ListView(f)
        | DataType::LargeListView(f) => check_type(f.data_type(), path, depth + 1),
        DataType::RunEndEncoded(_, values) => check_type(values.data_type(), path, depth),
        DataType::Map(entries, _) => match entries.data_type() {
            DataType::Struct(kv) => kv
                .iter()
                .try_for_each(|f| check_type(f.data_type(), path, depth + 1)),
            other => check_type(other, path, depth + 1),
        },
        DataType::Dictionary(_, value) => check_type(value, path, depth),
        _ => Ok(()),
    }
}

fn qualified(path: &[&str], name: &str) -> String {
    let parent = path
        .iter()
        .fold(String::new(), |parent, part| qualify(&parent, part));
    qualify(&parent, name)
}

fn qualify(path: &str, name: &str) -> String {
    #[cfg(test)]
    step(path.len() + name.len() + 1);
    if path.is_empty() {
        name.to_string()
    } else {
        format!("{path}.{name}")
    }
}

#[cfg(test)]
mod steps_tests;

#[cfg(test)]
mod tests;
