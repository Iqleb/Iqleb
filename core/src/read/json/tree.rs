use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::fmt;

use serde::ser::{Serialize, Serializer};
use serde_json::error::Category;

use crate::ValueType;

const MAX_PREALLOCATED_BYTES: usize = 1 << 20;

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Json {
    Null,
    Bool(bool),
    Int(i64),
    Num(Box<str>),
    Str(String),
    Bytes(Vec<u8>),
    Timestamp(i64),
    Array(Vec<Json>),
    Object(Record),
}

pub(crate) type Record = Vec<(String, Json)>;

pub(crate) fn record_bytes(record: &Record) -> u64 {
    let slots = record.capacity() * size_of::<(String, Json)>();
    let members = record
        .iter()
        .map(|(key, value)| key.len() as u64 + heap_bytes(value));
    slots as u64 + members.sum::<u64>()
}

fn heap_bytes(value: &Json) -> u64 {
    match value {
        Json::Null | Json::Bool(_) | Json::Int(_) | Json::Timestamp(_) => 0,
        Json::Num(text) => text.len() as u64,
        Json::Str(text) => text.len() as u64,
        Json::Bytes(bytes) => bytes.len() as u64,
        Json::Array(items) => {
            (items.capacity() * size_of::<Json>()) as u64
                + items.iter().map(heap_bytes).sum::<u64>()
        }
        Json::Object(record) => record_bytes(record),
    }
}

pub(crate) fn is_integer_literal(literal: &str) -> bool {
    literal != "-0" && !literal.contains(['.', 'e', 'E'])
}

pub(crate) fn underflows_to_zero(literal: &str) -> bool {
    let significand = literal.split(['e', 'E']).next().unwrap_or_default();
    significand.bytes().any(|b| matches!(b, b'1'..=b'9')) && literal.parse::<f64>() == Ok(0.0)
}

pub(crate) const OVERFLOW_PLACEHOLDER: f64 = 0.577_215_664_901_532_9;

pub(crate) fn overflows_float64_literal(literal: &str) -> bool {
    literal.parse::<f64>().is_ok_and(f64::is_infinite)
}

pub(crate) fn retry_with_placeholder_overflow<T>(
    bytes: &[u8],
    error: serde_json::Error,
    literals: &Literals,
    parse: impl FnOnce(&Literals, &[u8]) -> serde_json::Result<T>,
) -> serde_json::Result<T> {
    if !error.to_string().starts_with("number out of range") {
        return Err(error);
    }
    let Some(replaced) = replace_overflowing_numbers(bytes) else {
        return Err(error);
    };
    literals.restart();
    parse(literals, &replaced).map_err(|retry| {
        if literals.had_duplicate()
            || literals.exhausted()
            || matches!(retry.classify(), Category::Syntax | Category::Eof)
        {
            retry
        } else {
            error
        }
    })
}

fn replace_overflowing_numbers(bytes: &[u8]) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity((bytes.len() + 8).min(MAX_PREALLOCATED_BYTES));
    let mut changed = false;
    let mut at = 0;
    while at < bytes.len() {
        let start = at;
        match bytes[at] {
            b'"' => {
                at += 1;
                while at < bytes.len() && bytes[at] != b'"' {
                    at += if bytes[at] == b'\\' { 2 } else { 1 };
                }
                at = (at + 1).min(bytes.len());
                out.extend_from_slice(&bytes[start..at]);
            }
            b'-' | b'0'..=b'9' => {
                while at < bytes.len()
                    && matches!(bytes[at], b'-' | b'+' | b'.' | b'e' | b'E' | b'0'..=b'9')
                {
                    at += 1;
                }
                let token = &bytes[start..at];
                if overflows_float64(token) {
                    changed = true;
                    out.extend_from_slice(b"0.");
                    out.resize(out.len() + token.len() - 2, b'0');
                } else {
                    out.extend_from_slice(token);
                }
            }
            byte => {
                out.push(byte);
                at += 1;
            }
        }
    }
    changed.then_some(out)
}

fn overflows_float64(token: &[u8]) -> bool {
    let digits = |s: &[u8]| s.iter().all(u8::is_ascii_digit) && !s.is_empty();
    let body = token.strip_prefix(b"-").unwrap_or(token);
    let (mantissa, exponent) = match body.iter().position(|b| matches!(b, b'e' | b'E')) {
        Some(i) => (&body[..i], Some(&body[i + 1..])),
        None => (body, None),
    };
    let (whole, fraction) = match mantissa.iter().position(|&b| b == b'.') {
        Some(i) => (&mantissa[..i], Some(&mantissa[i + 1..])),
        None => (mantissa, None),
    };
    let valid = digits(whole)
        && (whole == b"0" || whole[0] != b'0')
        && fraction.is_none_or(digits)
        && exponent
            .is_none_or(|e| digits(e.strip_prefix(b"+").or(e.strip_prefix(b"-")).unwrap_or(e)));
    valid
        && std::str::from_utf8(token)
            .ok()
            .and_then(|text| text.parse::<f64>().ok())
            .is_some_and(f64::is_infinite)
}

impl Json {
    pub(crate) fn as_i64(&self) -> Option<i64> {
        match self {
            Json::Int(v) => Some(*v),
            _ => None,
        }
    }

    pub(crate) fn as_f64(&self) -> Option<f64> {
        match self {
            Json::Int(v) => Some(*v as f64),
            Json::Num(literal) => literal.parse().ok().filter(|v: &f64| v.is_finite()),
            _ => None,
        }
    }

    pub(crate) fn value_type(&self) -> ValueType {
        match self {
            Json::Null => ValueType::JsonNull,
            Json::Bool(_) => ValueType::JsonBoolean,
            Json::Int(_) | Json::Num(_) => ValueType::JsonNumber,
            Json::Str(_) | Json::Bytes(_) | Json::Timestamp(_) => ValueType::JsonString,
            Json::Array(_) => ValueType::JsonArray,
            Json::Object(_) => ValueType::JsonObject,
        }
    }

    pub(crate) fn text_form(&self) -> String {
        match self {
            Json::Bytes(bytes) => crate::binary::encode(bytes),
            Json::Timestamp(micros) => {
                arrow::temporal_conversions::timestamp_us_to_datetime(*micros).map_or_else(
                    || micros.to_string(),
                    |at| at.format("%Y-%m-%dT%H:%M:%S%.f").to_string(),
                )
            }
            Json::Str(text) => text.clone(),
            other => other.to_string(),
        }
    }

    pub(crate) fn as_bool(&self) -> Option<bool> {
        match self {
            Json::Bool(v) => Some(*v),
            _ => None,
        }
    }
}

impl fmt::Display for Json {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Json::Null => f.write_str("null"),
            Json::Bool(v) => write!(f, "{v}"),
            Json::Int(v) => write!(f, "{v}"),
            Json::Num(literal) => f.write_str(literal),
            Json::Str(text) => write_quoted(f, text),
            Json::Bytes(_) | Json::Timestamp(_) => write_quoted(f, &self.text_form()),
            Json::Array(items) => {
                f.write_str("[")?;
                for (i, item) in items.iter().enumerate() {
                    if i > 0 {
                        f.write_str(",")?;
                    }
                    item.fmt(f)?;
                }
                f.write_str("]")
            }
            Json::Object(entries) => {
                f.write_str("{")?;
                for (i, (key, value)) in entries.iter().enumerate() {
                    if i > 0 {
                        f.write_str(",")?;
                    }
                    write_quoted(f, key)?;
                    f.write_str(":")?;
                    value.fmt(f)?;
                }
                f.write_str("}")
            }
        }
    }
}

fn write_quoted(f: &mut fmt::Formatter, text: &str) -> fmt::Result {
    f.write_str(&serde_json::to_string(text).map_err(|_| fmt::Error)?)
}

impl Serialize for Json {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Json::Null => serializer.serialize_unit(),
            Json::Bool(v) => serializer.serialize_bool(*v),
            Json::Int(v) => serializer.serialize_i64(*v),
            Json::Num(literal) if is_integer_literal(literal) => match literal.parse::<u64>() {
                Ok(v) => serializer.serialize_u64(v),
                Err(_) => serializer.serialize_str(literal),
            },
            Json::Num(literal) => serializer.serialize_str(literal),
            Json::Str(text) => serializer.serialize_str(text),
            Json::Bytes(_) | Json::Timestamp(_) => serializer.serialize_str(&self.text_form()),
            Json::Array(items) => serializer.collect_seq(items),
            Json::Object(entries) => serializer.collect_map(entries.iter().map(|(k, v)| (k, v))),
        }
    }
}

pub(crate) fn first_duplicate(entries: &Record) -> Option<&str> {
    if entries.len() <= 16 {
        return entries.iter().enumerate().find_map(|(i, (key, _))| {
            entries[..i]
                .iter()
                .any(|(earlier, _)| earlier == key)
                .then_some(key.as_str())
        });
    }
    let mut seen = HashSet::with_capacity(entries.len().min(MAX_PREALLOCATED_BYTES));
    entries
        .iter()
        .find_map(|(key, _)| (!seen.insert(key.as_str())).then_some(key.as_str()))
}

pub(crate) struct Literals<'a> {
    bytes: &'a [u8],
    pos: Cell<usize>,
    skipped: Cell<usize>,
    duplicate: Cell<bool>,
    allowance: u64,
    charged: Cell<u64>,
    lists: Cell<u32>,
    keys: RefCell<Vec<String>>,
}

impl<'a> Literals<'a> {
    pub(crate) fn new(bytes: &'a [u8]) -> Self {
        Self::bounded(bytes, u64::MAX)
    }

    pub(crate) fn bounded(bytes: &'a [u8], allowance: u64) -> Self {
        Self {
            bytes,
            pos: Cell::new(0),
            skipped: Cell::new(0),
            duplicate: Cell::new(false),
            allowance,
            charged: Cell::new(0),
            lists: Cell::new(0),
            keys: RefCell::new(Vec::new()),
        }
    }

    pub(crate) fn restart(&self) {
        self.pos.set(0);
        self.skipped.set(0);
        self.duplicate.set(false);
        self.charged.set(0);
        self.lists.set(0);
        self.keys.borrow_mut().clear();
    }

    pub(crate) fn push_key(&self, key: &str) {
        self.keys.borrow_mut().push(key.to_string());
    }

    pub(crate) fn pop_key(&self) {
        self.keys.borrow_mut().pop();
    }

    pub(crate) fn key_path(&self, base: &str, key: &str) -> String {
        let keys = self.keys.borrow();
        let parts = (!base.is_empty())
            .then_some(base)
            .into_iter()
            .chain(keys.iter().map(String::as_str))
            .chain(std::iter::once(key));
        parts.collect::<Vec<_>>().join(".")
    }

    pub(crate) fn charged(&self) -> u64 {
        self.charged.get()
    }

    pub(crate) fn exhausted(&self) -> bool {
        self.charged.get() > self.allowance
    }

    pub(crate) fn lists(&self) -> u32 {
        self.lists.get()
    }

    pub(crate) fn enter_list(&self) {
        self.lists.set(self.lists.get() + 1);
    }

    pub(crate) fn leave_list(&self) {
        self.lists.set(self.lists.get() - 1);
    }

    pub(crate) fn charge(&self, bytes: u64) -> bool {
        self.charged.set(self.charged.get().saturating_add(bytes));
        !self.exhausted()
    }

    pub(crate) fn mark_duplicate(&self) {
        self.duplicate.set(true);
    }

    pub(crate) fn had_duplicate(&self) -> bool {
        self.duplicate.get()
    }

    pub(crate) fn skip(&self) {
        self.skipped.set(self.skipped.get() + 1);
    }

    pub(crate) fn next(&self) -> &'a str {
        let mut pos = self.pos.get();
        let mut literal = "";
        for _ in 0..=self.skipped.replace(0) {
            literal = self.scan(&mut pos);
        }
        self.pos.set(pos);
        literal
    }

    fn scan(&self, pos: &mut usize) -> &'a str {
        let bytes = self.bytes;
        let mut at = *pos;
        while at < bytes.len() {
            match bytes[at] {
                b'"' => {
                    at += 1;
                    while at < bytes.len() && bytes[at] != b'"' {
                        at += if bytes[at] == b'\\' { 2 } else { 1 };
                    }
                    at += 1;
                }
                b'-' | b'0'..=b'9' => {
                    let start = at;
                    while at < bytes.len()
                        && matches!(bytes[at], b'-' | b'+' | b'.' | b'e' | b'E' | b'0'..=b'9')
                    {
                        at += 1;
                    }
                    *pos = at;
                    return std::str::from_utf8(&bytes[start..at]).unwrap_or_default();
                }
                _ => at += 1,
            }
        }
        *pos = at;
        ""
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::read::json::parse_json;

    #[test]
    fn literals_stay_in_step_past_strings_that_look_like_numbers() {
        let text =
            r#"{"k1":"12\"34","a":[1e5,"9\\",-0,123456789012345678901234567890],"b":{"7":2.50}}"#;
        let Json::Object(record) = parse_json(text) else {
            panic!("an object");
        };
        assert_eq!(
            Json::Object(record).to_string(),
            r#"{"k1":"12\"34","a":[1e5,"9\\",-0,123456789012345678901234567890],"b":{"7":2.50}}"#
        );
    }

    #[test]
    fn underflow_needs_a_nonzero_significand_and_a_zero_parse() {
        for (literal, expected) in [
            ("1e-400", true),
            ("-1e-400", true),
            ("0.000001e-400", true),
            ("1E-400", true),
            ("5e-324", false),
            ("0e-999", false),
            ("-0.0", false),
            ("0.0e400", false),
            ("1e400", false),
            ("0.5", false),
        ] {
            assert_eq!(underflows_to_zero(literal), expected, "{literal}");
        }
    }

    #[test]
    fn integer_literals_exclude_negative_zero_and_floats() {
        for (literal, expected) in [
            ("0", true),
            ("-5", true),
            ("12345678901234567890123", true),
            ("-0", false),
            ("1.0", false),
            ("1e5", false),
            ("1E5", false),
        ] {
            assert_eq!(is_integer_literal(literal), expected, "{literal}");
        }
    }
}
