use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::Arc;

use arrow::array::{ArrayBuilder, ArrayRef, ListBuilder, RecordBatch, StringBuilder};
use arrow::datatypes::{DataType, Field, Schema, SchemaRef};

use super::records::Record;
#[cfg(test)]
use super::STEPS;
use super::{name_bytes, refused, Charge, IqlebError, MAX_COLUMNS, STAGE};

const BATCH_BYTES: usize = 64 * 1024 * 1024;

#[cfg(test)]
mod tests;

#[derive(Default)]
struct Occurrences {
    has_value: bool,
    total: u64,
    parents: u64,
    last_parent: Option<u64>,
}

fn parent(name: &str) -> Option<&str> {
    name.rsplit_once(['/', '@'])
        .map(|(path, _)| path)
        .filter(|path| !path.is_empty())
}

#[derive(Default)]
pub(super) struct Columns {
    pub(super) names: Vec<String>,
    pub(super) lists: Vec<bool>,
    index: HashMap<String, usize>,
    repeated_empty: HashSet<String>,
    pub(super) missing: u64,
    pub(super) affected: HashSet<usize>,
}

impl Columns {
    pub(super) fn index_of(&self, name: &str) -> Option<usize> {
        self.index.get(name).copied()
    }

    pub(super) fn learn(
        &mut self,
        record: &Record,
        path: &Path,
        element: &str,
        charge: &mut Charge,
    ) -> Result<(), IqlebError> {
        let mut seen: HashMap<&str, Occurrences> = HashMap::new();
        for (name, value) in &record.values {
            let closed_parents = parent(name).map(|p| seen.get(p).map_or(0, |count| count.total));
            let count = seen.entry(name).or_default();
            count.total += 1;
            count.has_value |= value.is_some();
            if closed_parents != count.last_parent {
                count.parents += 1;
                count.last_parent = closed_parents;
            }
            if value.is_some() && !self.index.contains_key(name) {
                if self.names.len() >= MAX_COLUMNS {
                    return Err(refused(path, format!("'{element}' records have more than the limit of {MAX_COLUMNS} distinct columns")));
                }
                charge.extend(STAGE, name_bytes(name))?;
                self.index.insert(name.clone(), self.names.len());
                self.names.push(name.clone());
                self.lists.push(self.repeated_empty.contains(name));
            }
        }
        let mut gaps = HashMap::new();
        for (&name, count) in &seen {
            if let Some(owners) = parent(name).and_then(|p| seen.get(p)) {
                if owners.total > count.parents {
                    gaps.insert(name, owners.total - count.parents);
                }
            }
            if count.total > 1 {
                if let Some(at) = self.index_of(name) {
                    self.lists[at] = true;
                } else if !self.repeated_empty.contains(name) {
                    charge.extend(STAGE, name_bytes(name))?;
                    self.repeated_empty.insert(name.to_owned());
                }
            }
        }
        if !gaps.is_empty() {
            for (name, count) in seen {
                if count.has_value {
                    for path in std::iter::successors(Some(name), |name| parent(name)) {
                        if let Some(missing) = gaps.get_mut(path) {
                            self.missing += std::mem::take(missing);
                            self.affected.insert(self.index[name]);
                        }
                    }
                }
            }
        }
        Ok(())
    }

    pub(super) fn schema(&self) -> SchemaRef {
        Arc::new(Schema::new(
            self.names
                .iter()
                .zip(&self.lists)
                .map(|(name, list)| {
                    let text = if *list {
                        DataType::List(Arc::new(Field::new("item", DataType::Utf8, true)))
                    } else {
                        DataType::Utf8
                    };
                    Field::new(name, text, true)
                })
                .collect::<Vec<_>>(),
        ))
    }
}

enum Column {
    Text(StringBuilder),
    List(ListBuilder<StringBuilder>),
}

impl Column {
    fn pad(&mut self, rows: usize) {
        match self {
            Self::Text(builder) => builder.append_nulls(rows - builder.len()),
            Self::List(builder) => builder.append_nulls(rows - builder.len()),
        }
    }
}

pub(super) struct Rows {
    columns: Vec<Column>,
    rows: usize,
    bytes: usize,
}

impl Rows {
    pub(super) fn new(lists: &[bool]) -> Self {
        Self {
            columns: lists
                .iter()
                .map(|list| {
                    if *list {
                        Column::List(ListBuilder::new(StringBuilder::new()))
                    } else {
                        Column::Text(StringBuilder::new())
                    }
                })
                .collect(),
            rows: 0,
            bytes: 0,
        }
    }

    pub(super) fn is_full(&self) -> bool {
        self.rows >= crate::read::BATCH_SIZE || self.bytes >= BATCH_BYTES
    }

    pub(super) fn is_empty(&self) -> bool {
        self.rows == 0
    }

    pub(super) fn push(&mut self, mut values: Vec<(usize, Option<String>)>) {
        values.sort_by_key(|(at, _)| *at);
        self.bytes += values
            .iter()
            .map(|(_, value)| value.as_ref().map_or(0, String::len))
            .sum::<usize>();
        self.bytes += 8 * self.columns.len();
        for cell in values.chunk_by(|one, next| one.0 == next.0) {
            #[cfg(test)]
            STEPS.with(|steps| steps.set(steps.get() + 1));
            let column = &mut self.columns[cell[0].0];
            column.pad(self.rows);
            match column {
                Column::Text(builder) => {
                    if cell.len() == 1 {
                        builder.append_option(cell[0].1.as_deref());
                    } else {
                        let texts: Vec<_> = cell
                            .iter()
                            .filter_map(|(_, text)| text.as_deref())
                            .collect();
                        builder.append_option((!texts.is_empty()).then(|| texts.join(" ")));
                    }
                }
                Column::List(builder) => {
                    builder.append_value(cell.iter().map(|(_, value)| value.as_deref()))
                }
            }
        }
        self.rows += 1;
    }

    pub(super) fn finish(
        &mut self,
        schema: &SchemaRef,
    ) -> Result<RecordBatch, arrow::error::ArrowError> {
        let arrays: Vec<ArrayRef> = self
            .columns
            .iter_mut()
            .map(|column| {
                #[cfg(test)]
                STEPS.with(|steps| steps.set(steps.get() + 1));
                column.pad(self.rows);
                match column {
                    Column::Text(builder) => Arc::new(builder.finish()) as ArrayRef,
                    Column::List(builder) => Arc::new(builder.finish()) as ArrayRef,
                }
            })
            .collect();
        self.rows = 0;
        self.bytes = 0;
        RecordBatch::try_new(schema.clone(), arrays)
    }
}
