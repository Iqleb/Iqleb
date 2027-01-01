use arrow::datatypes::{DataType, Field, Schema, SchemaRef};
use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use super::errors::{schema_too_large, too_many_fields};
use super::tree::{
    is_integer_literal, overflows_float64_literal, underflows_to_zero, Json, Record,
};
use super::{MAX_INFERENCE_DEPTH, MAX_JSON_SCHEMA_BYTES, MAX_JSON_SCHEMA_FIELDS};
use crate::read::dimensions::group_digits;
use crate::types::{ColKind, UiType};

const SPARSE_MIN_COLUMNS: u64 = 16;
const SPARSE_FACTOR: u64 = 16;
use crate::{IqlebError, Position};

const MAX_PREALLOCATED_FIELDS: usize = 16 * 1024;

#[derive(Debug)]
pub(crate) enum Shape {
    Flat,
    Known(TypeAcc),
    Unrepresentable,
}

impl Shape {
    fn observe_type(&mut self, seen: Option<DataType>, ragged: &mut bool) -> usize {
        let Some(seen) = seen else {
            *self = Shape::Unrepresentable;
            return 0;
        };
        match std::mem::replace(self, Shape::Flat) {
            Shape::Flat => {
                *self = Shape::Known(TypeAcc::from_type(&seen));
                datatype_footprint(&seen)
            }
            Shape::Known(mut have) => match have.absorb(&seen, 0, ragged) {
                Some(grown) => {
                    *self = Shape::Known(have);
                    grown
                }
                None => {
                    *self = Shape::Unrepresentable;
                    0
                }
            },
            Shape::Unrepresentable => {
                *self = Shape::Unrepresentable;
                0
            }
        }
    }
}

#[cfg(test)]
thread_local! {
    pub(crate) static STEPS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
pub(crate) fn step_by(count: usize) {
    STEPS.with(|steps| steps.set(steps.get() + count as u64));
}

#[cfg(test)]
pub(crate) fn step() {
    STEPS.with(|steps| steps.set(steps.get() + 1));
}

fn datatype_footprint(dt: &DataType) -> usize {
    #[cfg(test)]
    step();
    match dt {
        DataType::Struct(fields) => {
            1 + fields
                .iter()
                .map(|f| f.name().len() + datatype_footprint(f.data_type()))
                .sum::<usize>()
        }
        DataType::List(field) => 1 + datatype_footprint(field.data_type()),
        _ => 1,
    }
}

/// What one field's value contributes to its column: the kind every value contributes, and,
/// for an object or array, the nested type tree it also contributes (`None` inside when the
/// value nests deeper than inference represents).
pub(crate) enum FieldFacts {
    Scalar(ColKind),
    Nested(Option<DataType>, bool),
}

impl FieldFacts {
    fn of(value: &Json) -> Self {
        match value {
            Json::Object(_) | Json::Array(_) => {
                let mut ragged = false;
                let ty = infer_value_type(value, 0, &mut ragged);
                FieldFacts::Nested(ty, ragged)
            }
            _ => FieldFacts::Scalar(kind_of(value)),
        }
    }
}

#[derive(Default)]
pub(crate) struct JsonColumns {
    pub names: Vec<String>,
    pub kinds: Vec<ColKind>,
    pub shapes: Vec<Shape>,
    pub ragged: Vec<bool>,
    index: HashMap<String, usize>,
    schema_bytes: usize,
    unplaced_bytes: usize,
    pub rows: u64,
    cells: u64,
}

impl JsonColumns {
    pub fn scan_record(
        &mut self,
        path: &Path,
        record: &Record,
        at: Position,
    ) -> Result<(), IqlebError> {
        for (key, value) in record {
            let idx = self.intern(path, key, at)?;
            self.fold(path, idx, FieldFacts::of(value), at)?;
        }
        Ok(())
    }

    /// Column index for `key`, appending it in first-appearance order when it is new.
    pub fn intern(&mut self, path: &Path, key: &str, at: Position) -> Result<usize, IqlebError> {
        if let Some(&idx) = self.index.get(key) {
            return Ok(idx);
        }
        if self.names.len() >= MAX_JSON_SCHEMA_FIELDS {
            return Err(too_many_fields(path, at));
        }
        self.add_schema_bytes(path, key.len(), at)?;
        self.index.insert(key.to_string(), self.names.len());
        self.names.push(key.to_string());
        self.kinds.push(ColKind::Unknown);
        self.shapes.push(Shape::Flat);
        self.ragged.push(false);
        Ok(self.names.len() - 1)
    }

    pub fn fold(
        &mut self,
        path: &Path,
        idx: usize,
        facts: FieldFacts,
        at: Position,
    ) -> Result<(), IqlebError> {
        self.cells += 1;
        match facts {
            FieldFacts::Scalar(kind) => self.kinds[idx] = self.kinds[idx].merge(kind),
            FieldFacts::Nested(ty, mut ragged) => {
                self.kinds[idx] = self.kinds[idx].merge(ColKind::Nested);
                let grown = self.shapes[idx].observe_type(ty, &mut ragged);
                self.ragged[idx] |= ragged;
                if grown > 0 {
                    self.add_schema_bytes(path, grown, at)?;
                }
            }
        }
        Ok(())
    }

    #[inline]
    pub fn see(&mut self, column: usize, kind: ColKind) {
        let known = &mut self.kinds[column];
        if *known != kind {
            *known = known.merge(kind);
        }
    }

    pub fn count_cells(&mut self, cells: u64) {
        self.cells += cells;
    }

    pub fn merge(&mut self, path: &Path, later: JsonColumns) -> Option<()> {
        let at = Position::Record(1);
        let mut unplaced = false;
        for (idx, name) in later.names.iter().enumerate() {
            let column = self.intern(path, name, at).ok()?;
            self.kinds[column] = self.kinds[column].merge(later.kinds[idx]);
            let mut ragged = later.ragged[idx];
            let seen = match &later.shapes[idx] {
                Shape::Flat => continue,
                Shape::Known(known) => Some(known.to_type()),
                Shape::Unrepresentable => None,
            };
            let grown = self.shapes[column].observe_type(seen, &mut ragged);
            self.ragged[column] |= ragged;
            self.add_schema_bytes(path, grown, at).ok()?;
            unplaced |= matches!(self.shapes[column], Shape::Unrepresentable);
        }
        if unplaced {
            self.unplaced_bytes = self.unplaced_bytes.saturating_add(later.schema_bytes);
        }
        self.rows += later.rows;
        self.cells += later.cells;
        (self.schema_bytes.saturating_add(self.unplaced_bytes) <= MAX_JSON_SCHEMA_BYTES)
            .then_some(())
    }

    fn add_schema_bytes(
        &mut self,
        path: &Path,
        delta: usize,
        at: Position,
    ) -> Result<(), IqlebError> {
        self.schema_bytes = self.schema_bytes.saturating_add(delta);
        if self.schema_bytes > MAX_JSON_SCHEMA_BYTES {
            return Err(schema_too_large(path, at));
        }
        Ok(())
    }

    pub fn sparse_note(&self) -> Option<crate::Note> {
        let columns = self.names.len() as u64;
        let grid = self.rows.checked_mul(columns)?;
        if columns < SPARSE_MIN_COLUMNS || self.cells.checked_mul(SPARSE_FACTOR)? > grid {
            return None;
        }
        let text = format!(
            "Wrote {} columns, but only {} of {} cells hold a value: the records share few keys, so most cells are empty.",
            group_digits(columns),
            group_digits(self.cells),
            group_digits(grid),
        );
        Some(crate::Note::new(
            text,
            crate::NoteDetail {
                count: Some(columns),
                ..crate::NoteDetail::new(crate::NoteKind::SparseColumns)
            },
        ))
    }

    pub fn text_fallback_note(&self) -> Option<crate::Note> {
        use crate::note::{ChangeClass, ColumnChange};
        let text = format!(
            "nested -> JSON text (nests deeper than {MAX_INFERENCE_DEPTH} levels, has more than {MAX_JSON_SCHEMA_FIELDS} distinct members in one object, or mixes nested and plain values)"
        );
        let members = "nested -> members missing from some objects are written as null";
        let changes = self
            .names
            .iter()
            .zip(&self.shapes)
            .zip(&self.ragged)
            .zip(&self.kinds)
            .filter_map(|(((name, shape), ragged), kind)| match shape {
                Shape::Unrepresentable => Some(ColumnChange::new(name, ChangeClass::Type, &text)),
                Shape::Known(_) if *kind != ColKind::Nested => {
                    Some(ColumnChange::new(name, ChangeClass::Type, &text))
                }
                _ if *ragged => Some(ColumnChange::new(name, ChangeClass::Value, members)),
                _ => None,
            })
            .collect();
        crate::note::column_changes_note(changes)
    }

    pub fn needs_value_stringify(&self, ui_types: &[UiType]) -> bool {
        self.shapes
            .iter()
            .zip(ui_types)
            .any(|(shape, ui)| !matches!(shape, Shape::Flat) && *ui != UiType::Nested)
    }

    pub fn ui_types_forcing(&self, force_string: &[String]) -> Vec<UiType> {
        self.names
            .iter()
            .zip(&self.kinds)
            .zip(&self.shapes)
            .map(|((name, kind), shape)| {
                if force_string.iter().any(|c| c == name) || matches!(shape, Shape::Unrepresentable)
                {
                    UiType::String
                } else {
                    kind.to_ui()
                }
            })
            .collect()
    }

    pub fn schema_with(&self, ui_types: &[UiType]) -> SchemaRef {
        Arc::new(Schema::new(
            self.names
                .iter()
                .zip(ui_types)
                .zip(&self.shapes)
                .map(|((name, ui), shape)| {
                    let dt = match (ui, shape) {
                        (UiType::Nested, Shape::Known(acc)) => coerce_nulls(&acc.to_type()),
                        _ => ui.arrow_type(),
                    };
                    Field::new(name, dt, true)
                })
                .collect::<Vec<_>>(),
        ))
    }
}

pub(crate) fn infer_value_type(value: &Json, depth: u32, ragged: &mut bool) -> Option<DataType> {
    Some(match value {
        Json::Null => DataType::Null,
        Json::Bool(_) => DataType::Boolean,
        Json::Int(value) => wide_integer_marker(*value),
        Json::Num(literal)
            if is_integer_literal(literal)
                || underflows_to_zero(literal)
                || overflows_float64_literal(literal) =>
        {
            DataType::Utf8
        }
        Json::Num(_) => DataType::Float64,
        Json::Str(_) | Json::Bytes(_) | Json::Timestamp(_) => DataType::Utf8,
        Json::Array(_) | Json::Object(_) if depth >= MAX_INFERENCE_DEPTH => return None,
        Json::Object(map) if map.len() > MAX_JSON_SCHEMA_FIELDS => return None,
        Json::Array(items) => {
            let mut element = TypeAcc::empty();
            for item in items {
                let item = infer_value_type(item, depth + 1, ragged)?;
                element.absorb(&item, depth + 1, ragged)?;
            }
            DataType::List(Arc::new(Field::new("item", element.into_type(), true)))
        }
        Json::Object(map) => {
            let mut fields = Vec::with_capacity(map.len().min(MAX_PREALLOCATED_FIELDS));
            for (k, v) in map {
                fields.push(Field::new(k, infer_value_type(v, depth + 1, ragged)?, true));
            }
            DataType::Struct(fields.into())
        }
    })
}

#[derive(Debug)]
pub(crate) enum TypeAcc {
    Leaf(DataType),
    List(Box<TypeAcc>),
    Struct(StructAcc),
}

#[derive(Debug)]
pub(crate) struct StructAcc {
    fields: Vec<(String, TypeAcc)>,
    index: HashMap<String, usize>,
}

impl TypeAcc {
    pub(crate) fn empty() -> Self {
        TypeAcc::Leaf(DataType::Null)
    }

    pub(crate) fn to_type(&self) -> DataType {
        match self {
            TypeAcc::Leaf(dt) => dt.clone(),
            TypeAcc::List(inner) => {
                DataType::List(Arc::new(Field::new("item", inner.to_type(), true)))
            }
            TypeAcc::Struct(acc) => DataType::Struct(
                acc.fields
                    .iter()
                    .map(|(name, ty)| Field::new(name, ty.to_type(), true))
                    .collect(),
            ),
        }
    }

    fn from_type(dt: &DataType) -> Self {
        match dt {
            DataType::List(field) => TypeAcc::List(Box::new(Self::from_type(field.data_type()))),
            DataType::Struct(fields) => TypeAcc::Struct(StructAcc {
                index: fields
                    .iter()
                    .enumerate()
                    .map(|(i, f)| (f.name().clone(), i))
                    .collect(),
                fields: fields
                    .iter()
                    .map(|f| (f.name().clone(), Self::from_type(f.data_type())))
                    .collect(),
            }),
            other => TypeAcc::Leaf(other.clone()),
        }
    }

    pub(crate) fn into_type(self) -> DataType {
        match self {
            TypeAcc::Leaf(dt) => dt,
            TypeAcc::List(inner) => {
                DataType::List(Arc::new(Field::new("item", inner.into_type(), true)))
            }
            TypeAcc::Struct(acc) => DataType::Struct(
                acc.fields
                    .into_iter()
                    .map(|(name, ty)| Field::new(name, ty.into_type(), true))
                    .collect(),
            ),
        }
    }

    pub(crate) fn absorb(
        &mut self,
        seen: &DataType,
        depth: u32,
        ragged: &mut bool,
    ) -> Option<usize> {
        #[cfg(test)]
        step_by(
            1 + match seen {
                DataType::Struct(fields) => fields.len(),
                _ => 0,
            },
        );
        let is_leaf = matches!(self, TypeAcc::Leaf(_));
        let null_side =
            matches!(self, TypeAcc::Leaf(DataType::Null)) || matches!(seen, DataType::Null);
        match (&mut *self, seen) {
            (TypeAcc::List(have), DataType::List(item)) if depth < MAX_INFERENCE_DEPTH => {
                have.absorb(item.data_type(), depth + 1, ragged)
            }
            (TypeAcc::Struct(have), DataType::Struct(fields)) if depth < MAX_INFERENCE_DEPTH => {
                let before = have.fields.len();
                let mut shared = 0;
                let mut grown = 0;
                for field in fields.iter() {
                    match have.index.get(field.name().as_str()) {
                        Some(&at) => {
                            shared += 1;
                            grown +=
                                have.fields[at]
                                    .1
                                    .absorb(field.data_type(), depth + 1, ragged)?;
                        }
                        None => {
                            grown += field.name().len() + datatype_footprint(field.data_type());
                            have.index.insert(field.name().clone(), have.fields.len());
                            have.fields
                                .push((field.name().clone(), Self::from_type(field.data_type())));
                        }
                    }
                }
                if have.fields.len() > MAX_JSON_SCHEMA_FIELDS {
                    return None;
                }
                *ragged |= have.fields.len() != before || before != shared;
                Some(grown)
            }
            (TypeAcc::List(_) | TypeAcc::Struct(_), DataType::Null) => Some(0),
            _ if null_side || is_leaf || depth >= MAX_INFERENCE_DEPTH => {
                let have = std::mem::replace(self, TypeAcc::empty()).into_type();
                let merged = merge_types(&have, seen)?;
                let grown = datatype_footprint(&merged).saturating_sub(datatype_footprint(&have));
                *self = Self::from_type(&merged);
                Some(grown)
            }
            _ => None,
        }
    }
}

fn merge_types(a: &DataType, b: &DataType) -> Option<DataType> {
    use DataType::*;
    #[cfg(test)]
    step_by(1);
    match (a, b) {
        (Null, x) | (x, Null) => Some(x.clone()),
        (a, b) if a == b => Some(a.clone()),
        (Int64, Float64) | (Float64, Int64) => Some(Float64),
        (Int64, UInt64) | (UInt64, Int64) => Some(UInt64),
        (x, y) if crate::nested::is_nested(x) || crate::nested::is_nested(y) => None,
        _ => Some(Utf8),
    }
}

pub(crate) fn wide_integer_marker(value: i64) -> DataType {
    match ColKind::of_integer(value) {
        ColKind::WideInteger => DataType::UInt64,
        _ => DataType::Int64,
    }
}

fn coerce_nulls(dt: &DataType) -> DataType {
    match dt {
        DataType::UInt64 => DataType::Int64,
        DataType::Null => DataType::Utf8,
        DataType::List(f) => DataType::List(Arc::new(Field::new(
            f.name(),
            coerce_nulls(f.data_type()),
            true,
        ))),
        DataType::Struct(fields) => DataType::Struct(
            fields
                .iter()
                .map(|f| Field::new(f.name(), coerce_nulls(f.data_type()), true))
                .collect(),
        ),
        other => other.clone(),
    }
}

pub(crate) fn kind_of(value: &Json) -> ColKind {
    match value {
        Json::Null => ColKind::Unknown,
        Json::Bool(_) => ColKind::Boolean,
        Json::Int(value) => ColKind::of_integer(*value),
        Json::Num(literal)
            if is_integer_literal(literal)
                || underflows_to_zero(literal)
                || overflows_float64_literal(literal) =>
        {
            ColKind::Str
        }
        Json::Num(_) => ColKind::Float,
        Json::Str(_) => ColKind::Str,
        Json::Bytes(_) => ColKind::Binary,
        Json::Timestamp(_) => ColKind::Timestamp,
        Json::Object(_) | Json::Array(_) => ColKind::Nested,
    }
}

#[cfg(test)]
mod tests;
