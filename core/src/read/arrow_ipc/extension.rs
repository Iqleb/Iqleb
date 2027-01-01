use crate::error::bounded_name;
use crate::note::{ChangeClass, ColumnChange};
use arrow::datatypes::{DataType, Field, FieldRef};

const NAME_KEY: &str = "ARROW:extension:name";

fn children(data_type: &DataType) -> Vec<&FieldRef> {
    match data_type {
        DataType::Dictionary(_, value) => children(value),
        DataType::Struct(fields) => fields.iter().collect(),
        DataType::Union(fields, _) => fields.iter().map(|(_, field)| field).collect(),
        DataType::List(field)
        | DataType::LargeList(field)
        | DataType::ListView(field)
        | DataType::LargeListView(field)
        | DataType::FixedSizeList(field, _)
        | DataType::Map(field, _)
        | DataType::RunEndEncoded(_, field) => vec![field],
        _ => Vec::new(),
    }
}

fn first_name(field: &Field) -> Option<&str> {
    let mut pending = vec![field];
    while let Some(current) = pending.pop() {
        if let Some(name) = current.metadata().get(NAME_KEY).filter(|n| !n.is_empty()) {
            return Some(name);
        }
        pending.extend(
            children(current.data_type())
                .into_iter()
                .rev()
                .map(|f| &**f),
        );
    }
    None
}

pub(super) fn column_change(field: &Field) -> Option<ColumnChange> {
    let name = bounded_name(first_name(field)?);
    Some(ColumnChange::new(
        field.name(),
        ChangeClass::Value,
        format!("{name} extension -> stored values (extension meaning not applied)"),
    ))
}
