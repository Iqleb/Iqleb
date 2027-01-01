use std::sync::Arc;

use arrow::array::{ArrayRef, ListBuilder, RecordBatch, StringBuilder};
use arrow::datatypes::{DataType, Field, Schema, SchemaRef};

pub(super) const BATCH_ROWS: usize = super::super::BATCH_SIZE;

const BATCH_BYTES: usize = 64 * 1024 * 1024;

#[derive(Clone, Copy)]
pub(super) enum Kind {
    Text,
    List,
}

pub(super) enum Cell {
    Null,
    Text(String),
    List(Vec<String>),
}

pub(super) fn text(value: impl Into<String>) -> Cell {
    let value = value.into();
    if value.is_empty() {
        Cell::Null
    } else {
        Cell::Text(value)
    }
}

enum Column {
    Text(StringBuilder),
    List(ListBuilder<StringBuilder>),
}

pub(super) struct Table {
    spec: &'static [(&'static str, Kind)],
    columns: Vec<Column>,
    rows: usize,
    bytes: usize,
}

impl Table {
    pub(super) fn new(spec: &'static [(&'static str, Kind)]) -> Self {
        Self {
            spec,
            columns: spec
                .iter()
                .map(|(_, kind)| match kind {
                    Kind::Text => Column::Text(StringBuilder::new()),
                    Kind::List => Column::List(ListBuilder::new(StringBuilder::new())),
                })
                .collect(),
            rows: 0,
            bytes: 0,
        }
    }

    pub(super) fn schema(spec: &'static [(&'static str, Kind)]) -> SchemaRef {
        Arc::new(Schema::new(
            spec.iter()
                .map(|(name, kind)| {
                    Field::new(
                        *name,
                        match kind {
                            Kind::Text => DataType::Utf8,
                            Kind::List => {
                                DataType::List(Arc::new(Field::new("item", DataType::Utf8, true)))
                            }
                        },
                        true,
                    )
                })
                .collect::<Vec<_>>(),
        ))
    }

    pub(super) fn is_full(&self) -> bool {
        self.rows >= BATCH_ROWS || self.bytes >= BATCH_BYTES
    }

    pub(super) fn is_empty(&self) -> bool {
        self.rows == 0
    }

    pub(super) fn push(&mut self, row: Vec<Cell>) {
        for (column, cell) in self.columns.iter_mut().zip(row) {
            match (column, cell) {
                (Column::Text(builder), Cell::Text(value)) => {
                    self.bytes += value.len();
                    builder.append_value(value);
                }
                (Column::List(builder), Cell::List(values)) => {
                    for value in values {
                        self.bytes += value.len();
                        builder.values().append_value(value);
                    }
                    builder.append(true);
                }
                (Column::Text(builder), _) => builder.append_null(),
                (Column::List(builder), _) => builder.append(false),
            }
        }
        self.rows += 1;
        self.bytes += self.spec.len() * 8;
    }

    pub(super) fn finish(
        &mut self,
        schema: &SchemaRef,
    ) -> Result<RecordBatch, arrow::error::ArrowError> {
        let arrays: Vec<ArrayRef> = self
            .columns
            .iter_mut()
            .map(|column| match column {
                Column::Text(builder) => Arc::new(builder.finish()) as ArrayRef,
                Column::List(builder) => Arc::new(builder.finish()) as ArrayRef,
            })
            .collect();
        self.rows = 0;
        self.bytes = 0;
        RecordBatch::try_new(schema.clone(), arrays)
    }
}
