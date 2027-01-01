use std::collections::HashMap;
use std::ops::Range;
use std::sync::Arc;

use arrow::array::{
    ArrayRef, BooleanArray, BooleanBufferBuilder, Float64Array, Int64Array, RecordBatch,
    StringArray,
};
use arrow::buffer::{NullBuffer, OffsetBuffer};
use arrow::datatypes::{DataType, SchemaRef};

use super::flat::{Flat, Members, Names, Number, Scanner};
use super::BATCH_SIZE;

struct TextColumn {
    bytes: Vec<u8>,
    ends: Vec<i32>,
}

impl TextColumn {
    #[inline]
    fn push(&mut self, text: &str) -> Option<()> {
        let end = self.bytes.len() + text.len();
        self.bytes.extend_from_slice(text.as_bytes());
        self.ends.push(i32::try_from(end).ok()?);
        Some(())
    }
}

enum Values {
    Integer(Vec<i64>),
    Float(Vec<f64>),
    Boolean(BooleanBufferBuilder),
    Text(TextColumn),
}

struct Column {
    values: Values,
    rows: usize,
    gaps: Vec<Range<usize>>,
}

impl Column {
    fn new(data_type: &DataType) -> Option<Self> {
        let values = match data_type {
            DataType::Int64 => Values::Integer(Vec::new()),
            DataType::Float64 => Values::Float(Vec::new()),
            DataType::Boolean => Values::Boolean(BooleanBufferBuilder::new(0)),
            DataType::Utf8 => Values::Text(TextColumn {
                bytes: Vec::new(),
                ends: vec![0],
            }),
            _ => return None,
        };
        Some(Self {
            values,
            rows: 0,
            gaps: Vec::new(),
        })
    }

    #[inline]
    fn push(&mut self, row: usize, value: Flat) -> Option<()> {
        if matches!(value, Flat::Null) {
            return Some(());
        }
        if self.rows < row {
            self.fill(row);
        }
        self.rows = row + 1;
        match (&mut self.values, value) {
            (Values::Integer(values), Flat::Number(_, Number::Integer(value))) => {
                values.push(value)
            }
            (Values::Integer(values), Flat::Number(literal, _)) => {
                values.push(literal.parse().ok()?)
            }
            (Values::Float(values), Flat::Number(literal, number)) => {
                values.push(number.to_f64(literal)?)
            }
            (Values::Boolean(values), Flat::Bool(value)) => values.append(value),
            (Values::Text(values), Flat::Text(text) | Flat::Number(text, _)) => {
                values.push(text)?
            }
            (Values::Text(values), Flat::Escaped(quoted)) => {
                values.push(&serde_json::from_str::<String>(quoted).ok()?)?
            }
            (Values::Text(values), Flat::Bool(value)) => {
                values.push(if value { "true" } else { "false" })?
            }
            _ => return None,
        }
        Some(())
    }

    fn fill(&mut self, end: usize) {
        let gap = self.rows..end;
        match &mut self.values {
            Values::Integer(values) => gap.clone().for_each(|_| values.push(0)),
            Values::Float(values) => gap.clone().for_each(|_| values.push(0.0)),
            Values::Boolean(values) => values.append_n(gap.len(), false),
            Values::Text(values) => {
                let end = values.bytes.len() as i32;
                gap.clone().for_each(|_| values.ends.push(end));
            }
        }
        self.gaps.push(gap);
        self.rows = end;
    }

    fn finish(mut self, rows: usize) -> Option<ArrayRef> {
        if self.rows < rows {
            self.fill(rows);
        }
        let nulls = (!self.gaps.is_empty()).then(|| {
            let mut valid = BooleanBufferBuilder::new(rows);
            for gap in self.gaps {
                valid.append_n(gap.start - valid.len(), true);
                valid.append_n(gap.len(), false);
            }
            valid.append_n(rows - valid.len(), true);
            NullBuffer::new(valid.finish())
        });
        Some(match self.values {
            Values::Integer(values) => Arc::new(Int64Array::new(exact(values).into(), nulls)),
            Values::Float(values) => Arc::new(Float64Array::new(exact(values).into(), nulls)),
            Values::Boolean(mut values) => Arc::new(BooleanArray::new(values.finish(), nulls)),
            Values::Text(values) => Arc::new(
                StringArray::try_new(
                    OffsetBuffer::new(exact(values.ends).into()),
                    exact(values.bytes).into(),
                    nulls,
                )
                .ok()?,
            ),
        })
    }
}

fn exact<T>(mut values: Vec<T>) -> Vec<T> {
    values.shrink_to_fit();
    values
}

const CELL_BYTES: usize = 16;

struct Layout {
    names: Names,
    index: HashMap<String, usize>,
}

#[derive(Clone)]
pub(crate) struct FlatSchema {
    schema: SchemaRef,
    layout: Arc<Layout>,
}

impl FlatSchema {
    pub(crate) fn new(schema: &SchemaRef) -> Option<Self> {
        let mut names = Names::default();
        let mut index = HashMap::new();
        for (at, field) in schema.fields().iter().enumerate() {
            Column::new(field.data_type())?;
            names.push(field.name());
            index.insert(field.name().clone(), at);
        }
        Some(Self {
            schema: schema.clone(),
            layout: Arc::new(Layout { names, index }),
        })
    }

    pub(crate) fn schema(&self) -> &SchemaRef {
        &self.schema
    }

    pub(crate) fn row_bytes(&self) -> usize {
        self.schema.fields().len() * CELL_BYTES
    }

    pub(crate) fn decode_joined(
        &self,
        text: &str,
        ends: impl IntoIterator<Item = usize>,
    ) -> Option<RecordBatch> {
        let mut rows = Rows::new(self);
        let mut scanner = Scanner::new(text);
        for end in ends {
            rows.read(&mut scanner)?;
            if scanner.position() != end {
                return None;
            }
        }
        rows.finish(self)
    }

    pub(crate) fn decode_part(&self, text: &str, first: bool) -> Option<Vec<RecordBatch>> {
        let mut batches = Vec::new();
        let mut rows = Rows::new(self);
        Scanner::new(text).array_part(first, |scanner| {
            if rows.count == BATCH_SIZE {
                let full = std::mem::replace(&mut rows, Rows::new(self));
                batches.push(full.finish(self)?);
            }
            rows.read(scanner)
        })?;
        if rows.count > 0 {
            batches.push(rows.finish(self)?);
        }
        Some(batches)
    }

    pub(crate) fn decode_lines(&self, text: &str, batch_rows: usize) -> Option<Vec<RecordBatch>> {
        let mut batches = Vec::new();
        let mut scanner = Scanner::new(text);
        while !scanner.at_end() {
            let mut rows = Rows::new(self);
            while rows.count < batch_rows && !scanner.at_end() {
                rows.read(&mut scanner)?;
            }
            batches.push(rows.finish(self)?);
        }
        Some(batches)
    }
}

struct Rows<'a> {
    layout: &'a Layout,
    columns: Vec<Column>,
    filled: Vec<usize>,
    count: usize,
}

impl<'a> Rows<'a> {
    fn new(flat: &'a FlatSchema) -> Self {
        let columns: Vec<Column> = flat
            .schema
            .fields()
            .iter()
            .filter_map(|field| Column::new(field.data_type()))
            .collect();
        Self {
            layout: &flat.layout,
            filled: columns.iter().map(|_| 0).collect(),
            columns,
            count: 0,
        }
    }

    fn read(&mut self, scanner: &mut Scanner) -> Option<()> {
        self.count += 1;
        scanner.record(self)
    }

    fn finish(self, flat: &FlatSchema) -> Option<RecordBatch> {
        let rows = self.count;
        let columns = self
            .columns
            .into_iter()
            .map(|column| column.finish(rows))
            .collect::<Option<_>>()?;
        RecordBatch::try_new(flat.schema.clone(), columns).ok()
    }
}

impl Members for Rows<'_> {
    fn names(&self) -> &Names {
        &self.layout.names
    }

    fn column(&mut self, key: &str) -> Option<usize> {
        self.layout.index.get(key).copied()
    }

    #[inline]
    fn value(&mut self, column: usize, value: Flat) -> Option<()> {
        if self.filled[column] == self.count {
            return None;
        }
        self.filled[column] = self.count;
        self.columns[column].push(self.count - 1, value)
    }
}

#[cfg(test)]
mod tests;
