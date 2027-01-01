use arrow::array::{
    ArrayRef, BinaryBuilder, BooleanBuilder, Float64Builder, Int64Builder, RecordBatch,
    StringBuilder, TimestampMicrosecondBuilder,
};
use arrow::datatypes::{DataType, Field, Schema, SchemaRef};
use serde::de::{DeserializeSeed, Deserializer, MapAccess, SeqAccess, Visitor};
use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use super::discovery::{KeySeed, STOP};
use super::errors::type_error;
use super::nested_charge::NestedLedger;
use super::splitter::ElemStart;
use super::strict::{parse_element, StrictValueVisitor};
use super::tree::{Json, Literals, Record, OVERFLOW_PLACEHOLDER};
use super::{late_key_error, late_key_from_arrow_message};
use crate::types::UiType;
use crate::{Detail, IqlebError, Position, ValueType};

const MAX_PREALLOCATED_COLUMNS: usize = 16 * 1024;

const MAX_PREALLOCATED_ROWS: usize = 64 * 1024;

pub(super) enum ColumnScratch {
    Integer(Int64Builder),
    Float(Float64Builder),
    Boolean(BooleanBuilder),
    Text(StringBuilder),
    Binary(BinaryBuilder),
    Timestamp(TimestampMicrosecondBuilder),
    Nested(Vec<Json>),
}

impl ColumnScratch {
    fn new(ui: &UiType, rows: usize) -> Self {
        match ui {
            UiType::Integer => {
                ColumnScratch::Integer(Int64Builder::with_capacity(rows.min(MAX_PREALLOCATED_ROWS)))
            }
            UiType::Float => ColumnScratch::Float(Float64Builder::with_capacity(
                rows.min(MAX_PREALLOCATED_ROWS),
            )),
            UiType::Boolean => ColumnScratch::Boolean(BooleanBuilder::with_capacity(
                rows.min(MAX_PREALLOCATED_ROWS),
            )),
            UiType::Binary => ColumnScratch::Binary(BinaryBuilder::new()),
            UiType::Timestamp => ColumnScratch::Timestamp(TimestampMicrosecondBuilder::new()),
            UiType::Nested => ColumnScratch::Nested(Vec::new()),
            _ => ColumnScratch::Text(StringBuilder::with_capacity(
                rows,
                rows * TEXT_BYTES_PER_ROW,
            )),
        }
    }

    fn append(
        &mut self,
        name: &str,
        value: &Json,
        at: impl Fn() -> Position,
    ) -> Result<(), IqlebError> {
        if matches!(value, Json::Null) {
            self.append_null();
            return Ok(());
        }
        match self {
            ColumnScratch::Integer(b) => b.append_value(
                value
                    .as_i64()
                    .ok_or_else(|| type_error(name, value, ValueType::Integer, at()))?,
            ),
            ColumnScratch::Float(b) => b.append_value(
                value
                    .as_f64()
                    .ok_or_else(|| type_error(name, value, ValueType::Number, at()))?,
            ),
            ColumnScratch::Boolean(b) => b.append_value(
                value
                    .as_bool()
                    .ok_or_else(|| type_error(name, value, ValueType::Boolean, at()))?,
            ),
            ColumnScratch::Text(b) => b.append_value(value.text_form()),
            ColumnScratch::Binary(b) => match value {
                Json::Bytes(bytes) => b.append_value(bytes),
                _ => return Err(type_error(name, value, ValueType::JsonString, at())),
            },
            ColumnScratch::Timestamp(b) => match value {
                Json::Timestamp(micros) => b.append_value(*micros),
                _ => return Err(type_error(name, value, ValueType::JsonString, at())),
            },
            ColumnScratch::Nested(_) => {}
        }
        Ok(())
    }

    fn append_null(&mut self) {
        match self {
            ColumnScratch::Integer(b) => b.append_null(),
            ColumnScratch::Float(b) => b.append_null(),
            ColumnScratch::Boolean(b) => b.append_null(),
            ColumnScratch::Text(b) => b.append_null(),
            ColumnScratch::Binary(b) => b.append_null(),
            ColumnScratch::Timestamp(b) => b.append_null(),
            ColumnScratch::Nested(_) => {}
        }
    }

    fn take(&mut self, name: &str, value: Json, at: Position) -> Result<(), IqlebError> {
        match self {
            ColumnScratch::Nested(values) => values.push(value),
            column => column.append(name, &value, || at)?,
        }
        Ok(())
    }

    fn append_absent(&mut self) {
        match self {
            ColumnScratch::Nested(values) => values.push(Json::Null),
            column => column.append_null(),
        }
    }
}

const TEXT_BYTES_PER_ROW: usize = 16;

pub(crate) struct JsonBatcher {
    schema: SchemaRef,
    names: Vec<String>,
    ui_types: Vec<UiType>,
    index: HashMap<String, usize>,
    stamp: Vec<u64>,
    row: u64,
}

impl JsonBatcher {
    pub fn new(schema: SchemaRef, names: Vec<String>, ui_types: Vec<UiType>) -> Self {
        let index = names
            .iter()
            .enumerate()
            .map(|(idx, name)| (name.clone(), idx))
            .collect();
        let stamp = vec![0; names.len()];
        Self {
            schema,
            names,
            ui_types,
            index,
            stamp,
            row: 0,
        }
    }

    pub(super) fn scratch(&self, rows: usize) -> Vec<ColumnScratch> {
        self.ui_types
            .iter()
            .map(|ui| ColumnScratch::new(ui, rows))
            .collect()
    }

    pub fn build(
        &mut self,
        path: &Path,
        records: Vec<Record>,
        position: impl Fn(usize) -> Position,
        ledger: &NestedLedger,
    ) -> Result<RecordBatch, IqlebError> {
        let mut scratch = self.scratch(records.len());

        for (i, record) in records.into_iter().enumerate() {
            self.row += 1;
            let row = self.row;
            for (key, value) in record {
                let Some(&idx) = self.index.get(key.as_str()) else {
                    continue;
                };
                self.stamp[idx] = row;
                scratch[idx].take(&self.names[idx], value, position(i))?;
            }
            for (idx, column) in scratch.iter_mut().enumerate() {
                if self.stamp[idx] != row {
                    column.append_absent();
                }
            }
        }

        self.finish(path, scratch, ledger, &position)
    }

    pub(super) fn push(
        &mut self,
        batch: &mut BatchScratch,
        path: &Path,
        (bytes, elem): (&[u8], ElemStart),
        record_no: usize,
        direct: bool,
        ledger: &mut NestedLedger,
    ) -> Result<(), IqlebError> {
        self.row += 1;
        let at = Position::Record(record_no);
        let lits = ledger.literals(bytes);
        let visited = direct && self.visit(batch, bytes, at, &lits).is_ok();
        if visited || lits.exhausted() {
            ledger.settle(&lits)?;
        }
        if !visited {
            let held = ledger.holding();
            let mut retained = false;
            for (key, value) in parse_element(path, record_no, bytes, elem, ledger)? {
                let Some(&idx) = self.index.get(&key) else {
                    return Err(late_key_error(&key, Some(at)));
                };
                if self.stamp[idx] == self.row {
                    continue;
                }
                self.stamp[idx] = self.row;
                retained |= matches!(batch.columns[idx], ColumnScratch::Nested(_));
                if let Err(error) = batch.columns[idx].take(&self.names[idx], value, at) {
                    batch.wrong_type.get_or_insert(error);
                }
            }
            if !retained {
                ledger.release_since(held);
            }
        }
        for (idx, column) in batch.columns.iter_mut().enumerate() {
            if self.stamp[idx] != self.row {
                column.append_absent();
            }
        }
        Ok(())
    }

    fn visit(
        &mut self,
        batch: &mut BatchScratch,
        bytes: &[u8],
        at: Position,
        lits: &Literals,
    ) -> serde_json::Result<()> {
        let mut de = serde_json::Deserializer::from_slice(bytes);
        (&mut de).deserialize_map(DirectRecord {
            batcher: self,
            batch,
            at,
            lits,
        })?;
        de.end()
    }

    pub(super) fn finish(
        &self,
        path: &Path,
        mut scratch: Vec<ColumnScratch>,
        ledger: &NestedLedger,
        position: &impl Fn(usize) -> Position,
    ) -> Result<RecordBatch, IqlebError> {
        let mut columns: Vec<ArrayRef> =
            Vec::with_capacity(scratch.len().min(MAX_PREALLOCATED_COLUMNS));
        let mut grids = Vec::new();
        for (idx, column) in scratch.iter_mut().enumerate() {
            columns.push(match column {
                ColumnScratch::Integer(b) => Arc::new(b.finish()) as ArrayRef,
                ColumnScratch::Float(b) => Arc::new(b.finish()),
                ColumnScratch::Boolean(b) => Arc::new(b.finish()),
                ColumnScratch::Text(b) => Arc::new(b.finish()),
                ColumnScratch::Binary(b) => Arc::new(b.finish()),
                ColumnScratch::Timestamp(b) => Arc::new(b.finish()),
                ColumnScratch::Nested(values) => {
                    let dt = self.schema.field(idx).data_type();
                    grids.push(ledger.column_grid(dt, values)?);
                    build_nested_column(path, &self.names[idx], dt, values, position)?
                }
            });
        }

        RecordBatch::try_new(self.schema.clone(), columns).map_err(|e| IqlebError::ReadFailed {
            path: path.display().to_string(),
            detail: Detail::foreign(e),
        })
    }
}

pub(super) struct BatchScratch {
    pub(super) columns: Vec<ColumnScratch>,
    pub(super) wrong_type: Option<IqlebError>,
}

struct DirectRecord<'a> {
    batcher: &'a mut JsonBatcher,
    batch: &'a mut BatchScratch,
    at: Position,
    lits: &'a Literals<'a>,
}

impl<'de> Visitor<'de> for DirectRecord<'_> {
    type Value = ();

    fn expecting(&self, formatter: &mut std::fmt::Formatter) -> std::fmt::Result {
        formatter.write_str("a JSON object")
    }

    fn visit_map<M: MapAccess<'de>>(self, mut access: M) -> Result<(), M::Error> {
        let batcher = self.batcher;
        while let Some(key) = access.next_key_seed(KeySeed)? {
            let idx = match batcher.index.get(&*key) {
                Some(&idx) if batcher.stamp[idx] != batcher.row => idx,
                _ => return Err(serde::de::Error::custom(STOP)),
            };
            batcher.stamp[idx] = batcher.row;
            let taken = access
                .next_value_seed(DirectValue {
                    column: &mut self.batch.columns[idx],
                    name: &batcher.names[idx],
                    at: self.at,
                    lits: self.lits,
                })
                .inspect_err(|_| batcher.stamp[idx] = 0)?;
            if let Err(error) = taken {
                self.batch.wrong_type.get_or_insert(error);
            }
        }
        Ok(())
    }
}

struct DirectValue<'a> {
    column: &'a mut ColumnScratch,
    name: &'a str,
    at: Position,
    lits: &'a Literals<'a>,
}

impl DirectValue<'_> {
    fn take(self, value: Json) -> Result<(), IqlebError> {
        self.column.take(self.name, value, self.at)
    }

    fn take_number(self) -> Result<(), IqlebError> {
        let literal = self.lits.next();
        if let ColumnScratch::Text(builder) = self.column {
            builder.append_value(literal);
            return Ok(());
        }
        self.take(Json::Num(literal.into()))
    }
}

impl<'de> DeserializeSeed<'de> for DirectValue<'_> {
    type Value = Result<(), IqlebError>;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<Self::Value, D::Error> {
        deserializer.deserialize_any(self)
    }
}

impl<'de> Visitor<'de> for DirectValue<'_> {
    type Value = Result<(), IqlebError>;

    fn expecting(&self, formatter: &mut std::fmt::Formatter) -> std::fmt::Result {
        formatter.write_str("a JSON value")
    }

    fn visit_unit<E>(self) -> Result<Self::Value, E> {
        Ok(self.take(Json::Null))
    }

    fn visit_bool<E>(self, v: bool) -> Result<Self::Value, E> {
        Ok(self.take(Json::Bool(v)))
    }

    fn visit_i64<E>(self, v: i64) -> Result<Self::Value, E> {
        self.lits.skip();
        Ok(self.take(Json::Int(v)))
    }

    fn visit_u64<E>(self, v: u64) -> Result<Self::Value, E> {
        match i64::try_from(v) {
            Ok(v) => {
                self.lits.skip();
                Ok(self.take(Json::Int(v)))
            }
            Err(_) => Ok(self.take_number()),
        }
    }

    fn visit_f64<E>(self, v: f64) -> Result<Self::Value, E> {
        if let (ColumnScratch::Float(builder), false) =
            (&mut *self.column, v == OVERFLOW_PLACEHOLDER)
        {
            self.lits.skip();
            builder.append_value(v);
            return Ok(Ok(()));
        }
        Ok(self.take_number())
    }

    fn visit_str<E>(self, v: &str) -> Result<Self::Value, E> {
        if let ColumnScratch::Text(builder) = self.column {
            builder.append_value(v);
            return Ok(Ok(()));
        }
        Ok(self.take(Json::Str(v.to_string())))
    }

    fn visit_seq<A: SeqAccess<'de>>(self, access: A) -> Result<Self::Value, A::Error> {
        let value = StrictValueVisitor {
            path: self.name,
            lits: self.lits,
        }
        .visit_seq(access)?;
        Ok(self.take(value))
    }

    fn visit_map<M: MapAccess<'de>>(self, access: M) -> Result<Self::Value, M::Error> {
        let value = StrictValueVisitor {
            path: self.name,
            lits: self.lits,
        }
        .visit_map(access)?;
        Ok(self.take(value))
    }
}

struct OneMember<'a> {
    name: &'a str,
    value: &'a Json,
}

impl serde::Serialize for OneMember<'_> {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        use serde::ser::SerializeMap;
        let mut map = serializer.serialize_map(Some(1))?;
        map.serialize_entry(self.name, self.value)?;
        map.end()
    }
}

fn build_nested_column(
    path: &Path,
    name: &str,
    dt: &DataType,
    values: &[Json],
    position: &impl Fn(usize) -> Position,
) -> Result<ArrayRef, IqlebError> {
    let schema = Arc::new(Schema::new(vec![Field::new(name, dt.clone(), true)]));
    let conflict = |e: arrow::error::ArrowError| match late_key_from_arrow_message(&e.to_string()) {
        Some(key) => late_key_error(&key, Some(position(0))),
        None => IqlebError::ValueOutOfRange {
            column: name.to_string(),
            also: Vec::new(),
            rejected: Vec::new(),
            detail: Detail::foreign(e),
        },
    };

    let mut decoder = arrow::json::ReaderBuilder::new(schema)
        .with_batch_size(values.len().max(1))
        .with_coerce_primitive(true)
        .with_strict_mode(true)
        .build_decoder()
        .map_err(conflict)?;

    let rows: Vec<OneMember> = values
        .iter()
        .map(|value| OneMember { name, value })
        .collect();
    decoder.serialize(&rows).map_err(conflict)?;

    let mut parts: Vec<ArrayRef> = Vec::new();
    while let Some(batch) = decoder.flush().map_err(conflict)? {
        parts.push(batch.column(0).clone());
    }
    match parts.len() {
        0 => Ok(arrow::array::new_empty_array(dt)),
        1 => Ok(parts.remove(0)),
        _ => {
            let refs: Vec<&dyn arrow::array::Array> = parts.iter().map(|a| a.as_ref()).collect();
            arrow::compute::concat(&refs).map_err(|e| IqlebError::ReadFailed {
                path: path.display().to_string(),
                detail: Detail::foreign(e),
            })
        }
    }
}
