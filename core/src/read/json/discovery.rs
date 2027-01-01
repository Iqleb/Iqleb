//! Allocation-light complete schema discovery for JSON and JSON Lines.

use std::borrow::Cow;
use std::collections::HashSet;
use std::path::Path;
use std::sync::Arc;

use arrow::datatypes::{DataType, Field};
use serde::de::{DeserializeSeed, Deserializer, Error as _, MapAccess, SeqAccess, Visitor};

use super::flat::{Flat, Members, Names, Number, Scanner};
use super::infer::kind_of;
use super::tree::{
    is_integer_literal, overflows_float64_literal, underflows_to_zero, Json, Literals, Record,
};
use super::{
    wide_integer_marker, FieldFacts, JsonColumns, TypeAcc, MAX_INFERENCE_DEPTH,
    MAX_JSON_SCHEMA_FIELDS,
};
use crate::types::ColKind;
use crate::{IqlebError, Position};

/// Placeholder text for the serde error that stops the visitor early; every caller replaces it
/// with the budget error it stored or with the reference parse's own error.
pub(super) const STOP: &str = "schema discovery stopped";

const MAX_FLAT_MISSES: u32 = 16;

pub(crate) struct Discovery {
    cols: JsonColumns,
    names: Names,
    flat_misses: u32,
    stamp: Vec<u64>,
    /// This record's contributions, folded into `cols` only once the whole record parses.
    pending: Vec<(usize, FieldFacts)>,
    record: u64,
}

impl Discovery {
    pub fn new() -> Self {
        Self {
            cols: JsonColumns::default(),
            names: Names::default(),
            flat_misses: 0,
            stamp: Vec::new(),
            pending: Vec::new(),
            record: 0,
        }
    }

    pub fn columns(self) -> JsonColumns {
        self.cols
    }

    pub fn observe_flat(&mut self, path: &Path, scanner: &mut Scanner, at: Position) -> bool {
        if self.flat_misses >= MAX_FLAT_MISSES {
            return false;
        }
        for name in &self.cols.names[self.names.len()..] {
            self.names.push(name);
        }
        while self.stamp.len() < self.names.len() {
            self.stamp.push(0);
        }
        self.record += 1;
        let mut record = FlatRecord {
            discovery: self,
            path,
            at,
            members: 0,
        };
        let accepted = scanner.record(&mut record).is_some();
        let members = record.members;
        if accepted {
            self.flat_misses = 0;
            self.cols.rows += 1;
            self.cols.count_cells(members);
        } else {
            self.flat_misses += 1;
        }
        accepted
    }

    /// Folds one record's keys and types into the schema and discards the record.
    ///
    /// The visitor is a fast path over the same parser the decode pass uses. Anything it does
    /// not accept — a malformed record, a non-object, a strictly repeated key — is re-read by
    /// `reference`, the caller's own record parse, so discovery accepts exactly the records
    /// decoding accepts and fails with the same error text and position.
    pub fn observe(
        &mut self,
        path: &Path,
        bytes: &[u8],
        at: Position,
        reference: impl FnOnce() -> Result<Record, IqlebError>,
    ) -> Result<(), IqlebError> {
        let flat = std::str::from_utf8(bytes).is_ok_and(|text| {
            let mut scanner = Scanner::new(text);
            self.observe_flat(path, &mut scanner, at) && scanner.at_end()
        });
        if flat {
            return Ok(());
        }
        self.observe_parsed(path, bytes, at, reference)
    }

    pub fn observe_parsed(
        &mut self,
        path: &Path,
        bytes: &[u8],
        at: Position,
        reference: impl FnOnce() -> Result<Record, IqlebError>,
    ) -> Result<(), IqlebError> {
        self.cols.rows += 1;
        self.record += 1;
        self.pending.clear();

        let lits = Literals::new(bytes);
        let (parsed, failure) = {
            let mut sink = Sink {
                discovery: self,
                path,
                at,
                lits: &lits,
                failure: None,
            };
            let mut de = serde_json::Deserializer::from_slice(bytes);
            let parsed = RecordSeed(&mut sink)
                .deserialize(&mut de)
                .and_then(|()| de.end())
                .is_ok();
            (parsed, sink.failure)
        };

        if let Some(failure) = failure {
            return Err(failure);
        }
        if !parsed {
            let record = reference()?;
            return self.cols.scan_record(path, &record, at);
        }

        let mut pending = std::mem::take(&mut self.pending);
        let folded = pending
            .drain(..)
            .try_for_each(|(idx, facts)| self.cols.fold(path, idx, facts, at));
        self.pending = pending;
        folded
    }
}

struct FlatRecord<'a> {
    discovery: &'a mut Discovery,
    path: &'a Path,
    at: Position,
    members: u64,
}

impl Members for FlatRecord<'_> {
    fn names(&self) -> &Names {
        &self.discovery.names
    }

    fn column(&mut self, key: &str) -> Option<usize> {
        let discovery = &mut *self.discovery;
        let column = discovery.cols.intern(self.path, key, self.at).ok()?;
        if column == discovery.names.len() {
            discovery.names.push(key);
            discovery.stamp.push(0);
        }
        Some(column)
    }

    #[inline]
    fn value(&mut self, column: usize, value: Flat) -> Option<()> {
        let kind = match value {
            Flat::Null => ColKind::Unknown,
            Flat::Bool(_) => ColKind::Boolean,
            Flat::Number(_, Number::Integer(value)) => ColKind::of_integer(value),
            Flat::Number(_, Number::Decimal { .. }) => ColKind::Float,
            Flat::Text(_) => ColKind::Str,
            Flat::Number(literal, Number::Other) => long_number_kind(literal)?,
            Flat::Escaped(quoted) => serde_json::from_str::<String>(quoted)
                .is_ok()
                .then_some(ColKind::Str)?,
        };
        let discovery = &mut *self.discovery;
        if discovery.stamp[column] == discovery.record {
            return None;
        }
        discovery.stamp[column] = discovery.record;
        discovery.cols.see(column, kind);
        self.members += 1;
        Some(())
    }
}

fn long_number_kind(literal: &str) -> Option<ColKind> {
    if !is_integer_literal(literal) {
        let finite = !overflows_float64_literal(literal);
        return finite.then(|| kind_of(&Json::Num(literal.into())));
    }
    Some(literal.parse().map_or(ColKind::Str, ColKind::of_integer))
}

struct Sink<'a> {
    discovery: &'a mut Discovery,
    path: &'a Path,
    at: Position,
    lits: &'a Literals<'a>,
    failure: Option<IqlebError>,
}

impl Sink<'_> {
    fn field(&mut self, key: &str, facts: FieldFacts) -> bool {
        let discovery = &mut *self.discovery;
        let idx = match discovery.cols.intern(self.path, key, self.at) {
            Ok(idx) => idx,
            Err(error) => {
                self.failure = Some(error);
                return false;
            }
        };
        if discovery.stamp.len() <= idx {
            discovery.stamp.resize(idx + 1, 0);
        }
        if discovery.stamp[idx] == discovery.record {
            return false;
        }
        discovery.stamp[idx] = discovery.record;
        discovery.pending.push((idx, facts));
        true
    }
}

struct RecordSeed<'a, 'b>(&'a mut Sink<'b>);

impl<'de> DeserializeSeed<'de> for RecordSeed<'_, '_> {
    type Value = ();

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<(), D::Error> {
        deserializer.deserialize_map(self)
    }
}

impl<'de> Visitor<'de> for RecordSeed<'_, '_> {
    type Value = ();

    fn expecting(&self, formatter: &mut std::fmt::Formatter) -> std::fmt::Result {
        formatter.write_str("a JSON object")
    }

    fn visit_map<M: MapAccess<'de>>(self, mut access: M) -> Result<(), M::Error> {
        let lits = self.0.lits;
        while let Some(key) = access.next_key_seed(KeySeed)? {
            let seen = access.next_value_seed(ValueSeed { depth: 0, lits })?;
            let facts = match seen.kind {
                ColKind::Nested => FieldFacts::Nested(seen.ty, seen.ragged),
                kind => FieldFacts::Scalar(kind),
            };
            if !self.0.field(&key, facts) {
                return Err(M::Error::custom(STOP));
            }
        }
        Ok(())
    }
}

/// Borrows a key straight out of the input, allocating only for one carrying escapes.
pub(super) struct KeySeed;

impl<'de> DeserializeSeed<'de> for KeySeed {
    type Value = Cow<'de, str>;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<Cow<'de, str>, D::Error> {
        deserializer.deserialize_str(self)
    }
}

impl<'de> Visitor<'de> for KeySeed {
    type Value = Cow<'de, str>;

    fn expecting(&self, formatter: &mut std::fmt::Formatter) -> std::fmt::Result {
        formatter.write_str("an object key")
    }

    fn visit_borrowed_str<E>(self, key: &'de str) -> Result<Cow<'de, str>, E> {
        Ok(Cow::Borrowed(key))
    }

    fn visit_str<E>(self, key: &str) -> Result<Cow<'de, str>, E> {
        Ok(Cow::Owned(key.to_string()))
    }
}

/// What one value contributes, without the value itself: the kind `kind_of` gives it and the
/// type `infer_value_type` gives it at this depth.
struct Seen {
    kind: ColKind,
    ty: Option<DataType>,
    ragged: bool,
}

impl Seen {
    fn scalar(kind: ColKind, ty: DataType) -> Self {
        Seen {
            kind,
            ty: Some(ty),
            ragged: false,
        }
    }
}

struct ValueSeed<'a> {
    depth: u32,
    lits: &'a Literals<'a>,
}

impl<'de> DeserializeSeed<'de> for ValueSeed<'_> {
    type Value = Seen;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<Seen, D::Error> {
        deserializer.deserialize_any(self)
    }
}

impl<'de> Visitor<'de> for ValueSeed<'_> {
    type Value = Seen;

    fn expecting(&self, formatter: &mut std::fmt::Formatter) -> std::fmt::Result {
        formatter.write_str("a JSON value")
    }

    fn visit_unit<E>(self) -> Result<Seen, E> {
        Ok(Seen::scalar(ColKind::Unknown, DataType::Null))
    }

    fn visit_bool<E>(self, _: bool) -> Result<Seen, E> {
        Ok(Seen::scalar(ColKind::Boolean, DataType::Boolean))
    }

    fn visit_i64<E>(self, value: i64) -> Result<Seen, E> {
        self.lits.skip();
        Ok(Seen::scalar(
            ColKind::of_integer(value),
            wide_integer_marker(value),
        ))
    }

    fn visit_u64<E>(self, value: u64) -> Result<Seen, E> {
        self.lits.skip();
        Ok(if value <= i64::MAX as u64 {
            Seen::scalar(
                ColKind::of_integer(value as i64),
                wide_integer_marker(value as i64),
            )
        } else {
            Seen::scalar(ColKind::Str, DataType::Utf8)
        })
    }

    fn visit_f64<E>(self, value: f64) -> Result<Seen, E> {
        if value == 0.0 {
            return Ok(if underflows_to_zero(self.lits.next()) {
                Seen::scalar(ColKind::Str, DataType::Utf8)
            } else {
                Seen::scalar(ColKind::Float, DataType::Float64)
            });
        }
        if value.abs() < 2f64.powi(63) {
            self.lits.skip();
            return Ok(Seen::scalar(ColKind::Float, DataType::Float64));
        }
        Ok(if is_integer_literal(self.lits.next()) {
            Seen::scalar(ColKind::Str, DataType::Utf8)
        } else {
            Seen::scalar(ColKind::Float, DataType::Float64)
        })
    }

    fn visit_str<E>(self, _: &str) -> Result<Seen, E> {
        Ok(Seen::scalar(ColKind::Str, DataType::Utf8))
    }

    fn visit_seq<S: SeqAccess<'de>>(self, mut access: S) -> Result<Seen, S::Error> {
        let representable = self.depth < MAX_INFERENCE_DEPTH;
        let mut element = Some(TypeAcc::empty());
        let mut ragged = false;
        while let Some(item) = access.next_element_seed(ValueSeed {
            depth: self.depth + 1,
            lits: self.lits,
        })? {
            ragged |= item.ragged;
            element = match (element, item.ty) {
                (Some(mut have), Some(seen)) => have
                    .absorb(&seen, self.depth + 1, &mut ragged)
                    .map(|_| have),
                _ => None,
            };
        }
        Ok(Seen {
            kind: ColKind::Nested,
            ragged,
            ty: representable.then_some(element).flatten().map(|element| {
                DataType::List(Arc::new(Field::new("item", element.into_type(), true)))
            }),
        })
    }

    fn visit_map<M: MapAccess<'de>>(self, mut access: M) -> Result<Seen, M::Error> {
        let mut representable = self.depth < MAX_INFERENCE_DEPTH;
        let mut fields: Vec<Field> = Vec::new();
        let mut names: HashSet<Cow<'de, str>> = HashSet::new();
        let mut ragged = false;
        while let Some(key) = access.next_key_seed(KeySeed)? {
            let value = access.next_value_seed(ValueSeed {
                depth: self.depth + 1,
                lits: self.lits,
            })?;
            if names.contains(&key) {
                return Err(M::Error::custom(STOP));
            }
            ragged |= value.ragged;
            match value.ty {
                Some(ty) if names.len() < MAX_JSON_SCHEMA_FIELDS => {
                    fields.push(Field::new(key.as_ref(), ty, true))
                }
                _ => representable = false,
            }
            names.insert(key);
        }
        Ok(Seen {
            kind: ColKind::Nested,
            ragged,
            ty: representable.then(|| DataType::Struct(fields.into())),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::read::json::infer::{infer_value_type, Shape};
    use crate::read::json::parse_json;
    use std::path::PathBuf;

    const PATH: &str = "x.jsonl";

    fn reference(record: &str) -> JsonColumns {
        let Json::Object(map) = parse_json(record) else {
            panic!("{record} is an object");
        };
        let mut cols = JsonColumns::default();
        cols.scan_record(&PathBuf::from(PATH), &map, Position::Line(1))
            .expect("reference scan");
        cols
    }

    fn discovered(record: &str) -> JsonColumns {
        let mut discovery = Discovery::new();
        discovery
            .observe(
                &PathBuf::from(PATH),
                record.as_bytes(),
                Position::Line(1),
                || unreachable!("{record} is a record the visitor accepts"),
            )
            .expect("discovery observes the record");
        discovery.columns()
    }

    fn shapes(cols: &JsonColumns) -> Vec<Option<DataType>> {
        cols.shapes
            .iter()
            .map(|shape| match shape {
                Shape::Known(acc) => Some(acc.to_type()),
                _ => None,
            })
            .collect()
    }

    // Numeric boundaries, nulls, nested shapes, escaped and non-ASCII keys, and empty
    // containers: the cases where a second type dialect would quietly drift from the decoder's.
    const RECORDS: &[&str] = &[
        r#"{"i":1,"f":1.5,"s":"x","b":true,"n":null}"#,
        r#"{"big":9223372036854775808,"max":9223372036854775807,"neg":-7}"#,
        r#"{"nested":{"a":1,"b":[1,2]},"list":[{"c":null}]}"#,
        r#"{"esc\"aped":1,"uni\u00e9":2}"#,
        r#"{"empty":{},"none":[],"deep":{"x":{"y":[true,null]}}}"#,
        r#"{"mixed":[1,2.5,null],"structs":[{"k":1},{"k":"s"}]}"#,
        r#"{"ragged":[{"a":1},{"b":2}],"deep":{"p":[{"x":1},{}]},"same":[{"a":1,"b":2},{"b":3,"a":4}]}"#,
    ];

    #[test]
    fn the_visitor_and_the_value_scan_agree_on_every_column() {
        for record in RECORDS {
            let expected = reference(record);
            let actual = discovered(record);
            assert_eq!(actual.names, expected.names, "names for {record}");
            assert_eq!(actual.kinds, expected.kinds, "kinds for {record}");
            assert_eq!(shapes(&actual), shapes(&expected), "shapes for {record}");
            assert_eq!(actual.ragged, expected.ragged, "ragged for {record}");
        }
    }

    #[test]
    fn nested_type_trees_match_value_based_inference_exactly() {
        for record in RECORDS {
            let Json::Object(map) = parse_json(record) else {
                panic!("{record} is an object");
            };
            let expected: Vec<Option<DataType>> = map
                .iter()
                .map(|(_, value)| match value {
                    Json::Object(_) | Json::Array(_) => infer_value_type(value, 0, &mut false),
                    _ => None,
                })
                .collect();
            assert_eq!(shapes(&discovered(record)), expected, "{record}");
        }
    }

    #[test]
    fn number_literals_classify_by_their_source_text() {
        for (literal, expected) in [
            ("18446744073709551615", ColKind::Str),
            ("18446744073709551616", ColKind::Str),
            ("-9223372036854775809", ColKind::Str),
            ("123456789012345678901234567890", ColKind::Str),
            ("-123456789012345678901234567890", ColKind::Str),
            ("9223372036854775807", ColKind::WideInteger),
            ("-9223372036854775808", ColKind::WideInteger),
            ("1e5", ColKind::Float),
            ("1.0", ColKind::Float),
            ("1e300", ColKind::Float),
            ("-0", ColKind::Float),
            ("100000000000000000000.0", ColKind::Float),
        ] {
            let record = format!(r#"{{"before":1,"v":{literal},"after":2.5}}"#);
            let cols = discovered(&record);
            assert_eq!(
                cols.kinds,
                [ColKind::Integer, expected, ColKind::Float],
                "{literal}"
            );
            assert_eq!(cols.kinds, reference(&record).kinds, "{literal}");
        }
    }

    #[test]
    fn a_repeated_key_at_any_depth_falls_back_to_the_reference_parse() {
        for record in [
            r#"{"a":"text","a":1,"b":2}"#,
            r#"{"a":{"dup":1,"dup":"s"}}"#,
            r#"{"a":[{"dup":1,"dup":[2]}]}"#,
        ] {
            let mut discovery = Discovery::new();
            let error = discovery
                .observe(
                    &PathBuf::from(PATH),
                    record.as_bytes(),
                    Position::Line(1),
                    || {
                        Err(IqlebError::read(
                            Path::new(PATH),
                            "duplicate key 'dup' in record",
                        ))
                    },
                )
                .expect_err(&format!(
                    "{record}: a repeated key is the caller's parse to refuse"
                ));
            assert!(
                error.to_string().contains("duplicate key"),
                "{record}: the reference parse produces the error: {error}"
            );
        }
    }
}
