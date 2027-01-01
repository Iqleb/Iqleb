use arrow::datatypes::{DataType, Field, TimeUnit};
use parquet::basic::LogicalType;
use parquet::schema::types::Type;

use crate::note::{leaf_changes, ChangeClass, ColumnChange};

fn unit_name(unit: &TimeUnit) -> &'static str {
    match unit {
        TimeUnit::Second => "s",
        TimeUnit::Millisecond => "ms",
        TimeUnit::Microsecond => "us",
        TimeUnit::Nanosecond => "ns",
    }
}

fn trigger_label(dt: &DataType) -> Option<String> {
    Some(match dt {
        DataType::Decimal32(p, s) => format!("decimal32({p}, {s})"),
        DataType::Decimal64(p, s) => format!("decimal64({p}, {s})"),
        DataType::Decimal128(p, s) => format!("decimal128({p}, {s})"),
        DataType::Decimal256(p, s) => format!("decimal256({p}, {s})"),
        DataType::Time32(unit) => format!("time32({})", unit_name(unit)),
        DataType::Time64(unit) => format!("time64({})", unit_name(unit)),
        DataType::Duration(unit) => format!("duration({})", unit_name(unit)),
        DataType::Interval(_) => "interval".to_string(),
        DataType::Dictionary(_, _) => "dictionary".to_string(),
        DataType::RunEndEncoded(_, _) => "run-end encoded".to_string(),
        DataType::ListView(_) | DataType::LargeListView(_) => "list view".to_string(),
        _ => return None,
    })
}

fn flat_change(dt: &DataType) -> Option<(ChangeClass, String)> {
    use ChangeClass::{DecimalText, Type, Value};
    Some(match dt {
        DataType::Duration(_) | DataType::Interval(_) => {
            (Type, format!("{} -> ISO 8601 text", trigger_label(dt)?))
        }
        DataType::Decimal32(_, _)
        | DataType::Decimal64(_, _)
        | DataType::Decimal128(_, _)
        | DataType::Decimal256(_, _) => (DecimalText, format!("{} -> text", trigger_label(dt)?)),
        DataType::Time32(_) | DataType::Time64(_) => {
            (Type, format!("{} -> text", trigger_label(dt)?))
        }
        DataType::Timestamp(unit, Some(zone)) if *unit == TimeUnit::Nanosecond => (
            Value,
            format!("timestamp(ns) tz={zone} -> naive us (UTC instants, truncated)"),
        ),
        DataType::Timestamp(_, Some(zone)) => (
            Value,
            format!("timestamp tz={zone} -> naive (UTC instants)"),
        ),
        DataType::Timestamp(TimeUnit::Nanosecond, None) => {
            (Value, "ns -> us (truncated)".to_string())
        }
        DataType::Float16 => (Type, "float16 -> float64".to_string()),
        DataType::Float32 => (Type, "float32 -> float64".to_string()),
        DataType::FixedSizeBinary(size) => (Type, format!("fixed_size_binary({size}) -> binary")),
        _ => return None,
    })
}

fn visit_leaves(dt: &DataType, visit: &mut impl FnMut(&DataType)) {
    match dt {
        DataType::Struct(fields) => fields
            .iter()
            .for_each(|f| visit_leaves(f.data_type(), visit)),
        DataType::List(f)
        | DataType::LargeList(f)
        | DataType::FixedSizeList(f, _)
        | DataType::Map(f, _) => visit_leaves(f.data_type(), visit),
        DataType::ListView(f) | DataType::LargeListView(f) => {
            visit(dt);
            visit_leaves(f.data_type(), visit);
        }
        leaf => visit(leaf),
    }
}

fn push_unique<T: PartialEq>(list: &mut Vec<T>, item: T) {
    if !list.contains(&item) {
        list.push(item);
    }
}

pub(crate) fn column_change(field: &Field, nested_to_json: bool) -> Vec<ColumnChange> {
    column_change_noting(field, nested_to_json, true)
}

pub(crate) fn column_change_noting(
    field: &Field,
    nested_to_json: bool,
    note_timestamps: bool,
) -> Vec<ColumnChange> {
    let dt = match field.data_type() {
        DataType::Dictionary(_, value) => value.as_ref(),
        DataType::RunEndEncoded(_, values) => values.data_type(),
        other => other,
    };
    if !crate::nested::is_nested(dt) {
        return leaf_changes(field.name(), Vec::from_iter(flat_change(dt)), false);
    }
    let (mut triggers, mut changes) = (Vec::new(), Vec::new());
    visit_leaves(dt, &mut |leaf| match trigger_label(leaf) {
        Some(label) => push_unique(&mut triggers, label),
        None => flat_change(leaf)
            .filter(|_| note_timestamps || !matches!(leaf, DataType::Timestamp(..)))
            .into_iter()
            .for_each(|c| push_unique(&mut changes, c)),
    });
    if !nested_to_json {
        return leaf_changes(field.name(), changes, true);
    }
    let text = if triggers.is_empty() {
        "nested -> JSON text".to_string()
    } else {
        format!("nested -> JSON text ({})", triggers.join(", "))
    };
    vec![ColumnChange::new(field.name(), ChangeClass::Type, text)]
}

fn annotation_change(field: &Type) -> Option<&'static str> {
    Some(match field.get_basic_info().logical_type_ref()? {
        LogicalType::Variant(_) => {
            "VARIANT -> struct of stored bytes (Variant encoding, not decoded)"
        }
        LogicalType::Geometry(_) => "GEOMETRY -> binary (WKB bytes; CRS dropped)",
        LogicalType::Geography(_) => "GEOGRAPHY -> binary (WKB bytes; CRS and algorithm dropped)",
        _ => return None,
    })
}

fn has_annotation(field: &Type) -> Option<&'static str> {
    annotation_change(field).or_else(|| {
        field
            .is_group()
            .then(|| {
                field
                    .get_fields()
                    .iter()
                    .find_map(|child| has_annotation(child))
            })
            .flatten()
    })
}

pub(super) fn annotation_changes(root: &Type) -> Vec<ColumnChange> {
    root.get_fields()
        .iter()
        .filter_map(|field| {
            let text = has_annotation(field)?;
            Some(ColumnChange::new(field.name(), ChangeClass::Value, text))
        })
        .collect()
}
