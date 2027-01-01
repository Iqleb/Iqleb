use arrow::datatypes::{DataType, Field, Fields, Schema};
use std::ops::Range;
use std::sync::Arc;

fn is_text(data_type: &DataType) -> bool {
    match data_type {
        DataType::Utf8 | DataType::LargeUtf8 | DataType::Utf8View => true,
        DataType::Dictionary(_, value) => is_text(value),
        _ => false,
    }
}

fn as_binary(data_type: &DataType) -> DataType {
    match data_type {
        DataType::Utf8 => DataType::Binary,
        DataType::LargeUtf8 => DataType::LargeBinary,
        DataType::Utf8View => DataType::BinaryView,
        DataType::Dictionary(key, value) => {
            DataType::Dictionary(key.clone(), Box::new(as_binary(value)))
        }
        other => other.clone(),
    }
}

pub(super) type TextLeaf = (usize, Range<usize>, String);

struct Walk {
    keep: Option<Range<usize>>,
    next: usize,
    names: Vec<TextLeaf>,
}

impl Walk {
    fn field(&mut self, field: &Field, path: &str) -> Field {
        let data_type = match field.data_type() {
            DataType::Struct(children) => DataType::Struct(self.children(children, path, true)),
            DataType::List(item) => DataType::List(Arc::new(self.field(item, path))),
            DataType::LargeList(item) => DataType::LargeList(Arc::new(self.field(item, path))),
            DataType::ListView(item) => DataType::ListView(Arc::new(self.field(item, path))),
            DataType::LargeListView(item) => {
                DataType::LargeListView(Arc::new(self.field(item, path)))
            }
            DataType::RunEndEncoded(ends, values) => {
                DataType::RunEndEncoded(ends.clone(), Arc::new(self.field(values, path)))
            }
            DataType::FixedSizeList(item, size) => {
                DataType::FixedSizeList(Arc::new(self.field(item, path)), *size)
            }
            DataType::Map(entries, sorted) => {
                let (first, before) = (self.next, self.names.len());
                let entries = match entries.data_type() {
                    DataType::Struct(pair) => entries
                        .as_ref()
                        .clone()
                        .with_data_type(DataType::Struct(self.children(pair, path, false))),
                    _ => entries.as_ref().clone(),
                };
                for leaf in &mut self.names[before..] {
                    leaf.1 = first..self.next;
                }
                DataType::Map(Arc::new(entries), *sorted)
            }
            leaf => {
                let ordinal = self.next;
                self.next += 1;
                if !is_text(leaf) {
                    leaf.clone()
                } else {
                    self.names
                        .push((ordinal, ordinal..ordinal + 1, path.to_string()));
                    match &self.keep {
                        Some(keep) if !keep.contains(&ordinal) => as_binary(leaf),
                        _ => leaf.clone(),
                    }
                }
            }
        };
        field.clone().with_data_type(data_type)
    }

    fn children(&mut self, children: &Fields, path: &str, named: bool) -> Fields {
        children
            .iter()
            .map(|child| {
                let path = if named {
                    format!("{path}.{}", child.name())
                } else {
                    path.to_string()
                };
                Arc::new(self.field(child, &path))
            })
            .collect()
    }
}

pub(super) fn text_leaves(schema: &Schema, keep: Option<Range<usize>>) -> (Vec<TextLeaf>, Schema) {
    let mut walk = Walk {
        keep,
        next: 0,
        names: Vec::new(),
    };
    let fields: Vec<Field> = schema
        .fields()
        .iter()
        .map(|field| walk.field(field, field.name()))
        .collect();
    (
        walk.names,
        Schema::new_with_metadata(fields, schema.metadata().clone()),
    )
}
