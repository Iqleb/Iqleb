use std::collections::HashMap;
use std::sync::Arc;

use arrow::array::{
    ArrayRef, BooleanBuilder, Float64Builder, Int64Builder, RecordBatch, StringBuilder,
};
use arrow::datatypes::{DataType, Field, Schema, SchemaRef};

use crate::read::BATCH_SIZE;
use crate::types::ColKind;

pub(crate) const GEOMETRY_COLUMN: &str = "geometry";
pub(crate) const CRS_KEY: &str = "crs";
pub(crate) const FEATURE_ID_KEY: &str = "iqleb.geojson.feature_id";
pub(crate) const SPARSE_KEY: &str = "iqleb.geojson.sparse";
pub(crate) const MAX_COLUMNS: usize = 10_000;
pub(crate) const MAX_CELL_BYTES: usize = 16 * 1024 * 1024;
const CELLS_PER_BATCH: usize = 4_000_000;

#[derive(Debug, Clone)]
pub(crate) enum Cell {
    Bool(bool),
    Int(i64),
    Float(f64),
    Text(String),
}

impl Cell {
    fn kind(&self) -> ColKind {
        match self {
            Cell::Bool(_) => ColKind::Boolean,
            Cell::Int(value) => ColKind::of_integer(*value),
            Cell::Float(_) => ColKind::Float,
            Cell::Text(_) => ColKind::Str,
        }
    }
}

fn data_type(kind: ColKind) -> DataType {
    match kind {
        ColKind::Boolean => DataType::Boolean,
        ColKind::Integer | ColKind::WideInteger => DataType::Int64,
        ColKind::Float => DataType::Float64,
        _ => DataType::Utf8,
    }
}

#[derive(Clone, Copy)]
struct Seen {
    kind: ColKind,
    rows: usize,
}

impl Seen {
    fn note(&mut self, cell: &Cell) {
        self.rows += 1;
        self.kind = self.kind.merge(cell.kind());
    }

    fn used(self) -> bool {
        self.rows > 0
    }
}

pub(crate) fn geometry_schema(crs: &str, attributes: impl Iterator<Item = Field>) -> SchemaRef {
    let geometry = Field::new(GEOMETRY_COLUMN, DataType::Utf8, true)
        .with_metadata(HashMap::from([(CRS_KEY.to_owned(), crs.to_owned())]));
    let fields: Vec<_> = std::iter::once(geometry).chain(attributes).collect();
    Arc::new(Schema::new(fields))
}

#[derive(Default)]
pub(crate) struct Table {
    names: Vec<String>,
    lookup: HashMap<String, usize>,
    seen: Vec<Seen>,
    geometry: Vec<Option<String>>,
    rows: Vec<Vec<(usize, Cell)>>,
    pub(crate) lost_repeats: u64,
    pub(crate) feature_id: Option<usize>,
}

impl Table {
    pub(crate) fn len(&self) -> usize {
        self.rows.len()
    }

    pub(crate) fn column(&mut self, name: &str) -> Result<usize, String> {
        if let Some(index) = self.lookup.get(name) {
            return Ok(*index);
        }
        if name == GEOMETRY_COLUMN {
            return Err(format!(
                "an attribute is already named '{GEOMETRY_COLUMN}', the name of the geometry column"
            ));
        }
        if self.names.len() >= MAX_COLUMNS {
            return Err(format!("more than {MAX_COLUMNS} attribute columns"));
        }
        self.names.push(name.to_owned());
        self.seen.push(Seen {
            kind: ColKind::Unknown,
            rows: 0,
        });
        self.lookup.insert(name.to_owned(), self.names.len() - 1);
        Ok(self.names.len() - 1)
    }

    pub(crate) fn null(&mut self, name: &str) -> Result<(), String> {
        let column = self.column(name)?;
        self.seen[column].rows += 1;
        Ok(())
    }

    pub(crate) fn push_xml(
        &mut self,
        geometry: Option<String>,
        mut cells: Vec<(usize, Cell)>,
    ) -> Result<(), String> {
        let empty = |cell: &Cell| matches!(cell, Cell::Text(text) if text.is_empty());
        let blank = |cell: &Cell| matches!(cell, Cell::Text(text) if text.trim().is_empty());
        cells.sort_by_key(|(index, cell)| (*index, blank(cell), empty(cell)));
        cells.dedup_by(|(index, cell), (kept, _)| index == kept && empty(cell));
        self.push(geometry, cells)
    }

    pub(crate) fn push(
        &mut self,
        geometry: Option<String>,
        mut cells: Vec<(usize, Cell)>,
    ) -> Result<(), String> {
        cells.sort_by_key(|(index, _)| *index);
        cells.dedup_by(|(index, cell), (kept_index, kept)| {
            let repeats = index == kept_index;
            self.lost_repeats += u64::from(repeats && text_of(cell) != text_of(kept));
            repeats
        });
        for (index, cell) in &cells {
            if let Cell::Text(text) = cell {
                if text.len() > MAX_CELL_BYTES {
                    return Err(format!(
                        "an attribute value of {} bytes, above the {MAX_CELL_BYTES}-byte limit",
                        text.len()
                    ));
                }
            }
            self.seen[*index].note(cell);
        }
        self.geometry.push(geometry);
        self.rows.push(cells);
        Ok(())
    }

    pub(crate) fn schema(&self, crs: &str) -> SchemaRef {
        geometry_schema(
            crs,
            self.names
                .iter()
                .zip(&self.seen)
                .enumerate()
                .filter(|(_, (_, seen))| seen.used())
                .map(|(index, (name, seen))| {
                    let mut metadata = HashMap::new();
                    if seen.rows < self.rows.len() {
                        metadata.insert(SPARSE_KEY.to_owned(), "true".to_owned());
                    }
                    if self.feature_id == Some(index) {
                        metadata.insert(FEATURE_ID_KEY.to_owned(), "true".to_owned());
                    }
                    Field::new(name, data_type(seen.kind), true).with_metadata(metadata)
                }),
        )
    }

    pub(crate) fn batches(self, schema: SchemaRef) -> Batches {
        let mut position = 0;
        let slot = self
            .seen
            .iter()
            .map(|seen| {
                seen.used().then(|| {
                    position += 1;
                    position - 1
                })
            })
            .collect();
        Batches {
            table: self,
            schema,
            slot,
            next: 0,
        }
    }
}

pub(crate) struct Batches {
    table: Table,
    schema: SchemaRef,
    slot: Vec<Option<usize>>,
    next: usize,
}

enum Column {
    Bool(BooleanBuilder),
    Int(Int64Builder),
    Float(Float64Builder),
    Text(StringBuilder),
}

impl Column {
    fn new(data_type: &DataType) -> Self {
        match data_type {
            DataType::Boolean => Column::Bool(BooleanBuilder::new()),
            DataType::Int64 => Column::Int(Int64Builder::new()),
            DataType::Float64 => Column::Float(Float64Builder::new()),
            _ => Column::Text(StringBuilder::new()),
        }
    }

    fn append(&mut self, cell: Option<&Cell>) {
        match (self, cell) {
            (Column::Bool(b), Some(Cell::Bool(v))) => b.append_value(*v),
            (Column::Int(b), Some(Cell::Int(v))) => b.append_value(*v),
            (Column::Float(b), Some(Cell::Float(v))) => b.append_value(*v),
            (Column::Float(b), Some(Cell::Int(v))) => b.append_value(*v as f64),
            (Column::Text(b), Some(cell)) => b.append_value(text_of(cell)),
            (Column::Bool(b), _) => b.append_null(),
            (Column::Int(b), _) => b.append_null(),
            (Column::Float(b), _) => b.append_null(),
            (Column::Text(b), None) => b.append_null(),
        }
    }

    fn finish(self) -> ArrayRef {
        match self {
            Column::Bool(mut b) => Arc::new(b.finish()),
            Column::Int(mut b) => Arc::new(b.finish()),
            Column::Float(mut b) => Arc::new(b.finish()),
            Column::Text(mut b) => Arc::new(b.finish()),
        }
    }
}

impl Iterator for Batches {
    type Item = Result<RecordBatch, arrow::error::ArrowError>;

    fn next(&mut self) -> Option<Self::Item> {
        let total = self.table.rows.len();
        if self.next >= total {
            return None;
        }
        let width = self.schema.fields().len().max(1);
        let step = (CELLS_PER_BATCH / width).clamp(1, BATCH_SIZE);
        let end = (self.next + step).min(total);
        let range = self.next..end;
        self.next = end;
        let mut geometry = StringBuilder::new();
        for cell in &mut self.table.geometry[range.clone()] {
            geometry.append_option(cell.take());
        }
        let mut columns: Vec<Column> = self
            .schema
            .fields()
            .iter()
            .skip(1)
            .map(|field| Column::new(field.data_type()))
            .collect();
        for row in &mut self.table.rows[range] {
            let cells = std::mem::take(row);
            let mut cells = cells.iter().peekable();
            for (index, slot) in self.slot.iter().enumerate() {
                let Some(position) = slot else { continue };
                let cell = match cells.peek() {
                    Some((at, _)) if *at == index => cells.next().map(|(_, cell)| cell),
                    _ => None,
                };
                columns[*position].append(cell);
            }
        }
        let mut arrays: Vec<ArrayRef> = vec![Arc::new(geometry.finish())];
        arrays.extend(columns.into_iter().map(Column::finish));
        Some(RecordBatch::try_new(self.schema.clone(), arrays))
    }
}

fn text_of(cell: &Cell) -> String {
    match cell {
        Cell::Bool(value) => value.to_string(),
        Cell::Int(value) => value.to_string(),
        Cell::Float(value) => value.to_string(),
        Cell::Text(value) => value.clone(),
    }
}
