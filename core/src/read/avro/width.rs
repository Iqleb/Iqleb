use std::fmt;
use std::fs::File;
use std::io::{BufReader, Read};
use std::path::Path;

use serde::de::{DeserializeSeed, Deserializer, MapAccess, SeqAccess, Visitor};

use crate::convert::admission::over_budget;
use crate::convert::resources::process_resources;
use crate::IqlebError;

const BYTES_PER_FIELD: u64 = 2560;

pub(super) fn check(path: &Path) -> Result<(), IqlebError> {
    let Some(schema) = declared_schema(path) else {
        return Ok(());
    };
    let Some(fields) = count_fields(&schema) else {
        return Ok(());
    };
    let bytes = fields
        .saturating_mul(BYTES_PER_FIELD)
        .saturating_add(reference_bytes(&schema));
    let bytes = usize::try_from(bytes).unwrap_or(usize::MAX);
    let limit = process_resources().limits().1;
    if bytes > limit {
        return Err(over_budget(
            path,
            &format!("Avro schema of {fields} fields"),
            bytes,
            limit,
            bytes,
        ));
    }
    Ok(())
}

pub(super) fn read_long(reader: &mut impl Read) -> Option<i64> {
    let mut value = 0u64;
    for shift in (0..70).step_by(7) {
        let mut byte = [0u8];
        reader.read_exact(&mut byte).ok()?;
        value |= u64::from(byte[0] & 0x7f).checked_shl(shift)?;
        if byte[0] & 0x80 == 0 {
            return Some((value >> 1) as i64 ^ -((value & 1) as i64));
        }
    }
    None
}

pub(super) fn read_bytes(reader: &mut impl Read, limit: u64) -> Option<Vec<u8>> {
    let len = u64::try_from(read_long(reader)?)
        .ok()
        .filter(|&len| len <= limit)?;
    let mut bytes = Vec::new();
    reader
        .take(len.min(super::MAX_AVRO_ALLOCATION_BYTES as u64))
        .read_to_end(&mut bytes)
        .ok()
        .filter(|&read| read as u64 == len)?;
    Some(bytes)
}

pub(super) fn declared_schema(path: &Path) -> Option<Vec<u8>> {
    let mut reader = BufReader::new(File::open(path).ok()?);
    reader.seek_relative(4).ok()?;
    loop {
        let mut entries = read_long(&mut reader)?;
        if entries == 0 {
            return None;
        }
        if entries < 0 {
            read_long(&mut reader)?;
            entries = entries.checked_neg()?;
        }
        for _ in 0..entries {
            let key = read_bytes(&mut reader, super::MAX_AVRO_ALLOCATION_BYTES as u64)?;
            let value = read_bytes(&mut reader, super::MAX_AVRO_ALLOCATION_BYTES as u64)?;
            if key == b"avro.schema" {
                return Some(value);
            }
        }
    }
}

pub(super) fn reference_bytes(schema: &[u8]) -> u64 {
    let Ok(root) = serde_json::from_slice::<serde_json::Value>(schema) else {
        return 0;
    };
    let (mut strings, mut longest, mut pending) = (0u64, 0u64, vec![(root, false)]);
    while let Some((value, is_name)) = pending.pop() {
        match value {
            serde_json::Value::String(text) => {
                strings += 1;
                if is_name {
                    longest = longest.max(text.len() as u64);
                }
            }
            serde_json::Value::Array(items) => {
                pending.extend(items.into_iter().map(|item| (item, false)));
            }
            serde_json::Value::Object(members) => {
                pending.extend(
                    members
                        .into_iter()
                        .map(|(key, item)| (item, key == "name" || key == "namespace")),
                );
            }
            _ => {}
        }
    }
    strings.saturating_mul(longest)
}

fn count_fields(schema: &[u8]) -> Option<u64> {
    Count(false)
        .deserialize(&mut serde_json::Deserializer::from_slice(schema))
        .ok()
        .map(|(total, _)| total)
}

struct Count(bool);

impl<'de> DeserializeSeed<'de> for Count {
    type Value = (u64, bool);

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<(u64, bool), D::Error> {
        deserializer.deserialize_any(self)
    }
}

impl<'de> Visitor<'de> for Count {
    type Value = (u64, bool);

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("a JSON value")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<(u64, bool), A::Error> {
        let (mut total, mut fields, mut record) = (0, 0, false);
        while let Some(key) = map.next_key::<String>()? {
            let (count, is_record) = map.next_value_seed(Count(key == "fields"))?;
            match key.as_str() {
                "fields" => fields = count,
                "type" => {
                    record |= is_record;
                    total += count;
                }
                _ => total += count,
            }
        }
        Ok((total + if record { fields } else { 0 }, false))
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<(u64, bool), A::Error> {
        let mut total = 0;
        while let Some((nested, _)) = seq.next_element_seed(Count(false))? {
            total += nested + u64::from(self.0);
        }
        Ok((total, false))
    }

    fn visit_str<E>(self, value: &str) -> Result<(u64, bool), E> {
        Ok((0, value == "record" || value == "error"))
    }

    fn visit_bool<E>(self, _: bool) -> Result<(u64, bool), E> {
        Ok((0, false))
    }

    fn visit_i64<E>(self, _: i64) -> Result<(u64, bool), E> {
        Ok((0, false))
    }

    fn visit_u64<E>(self, _: u64) -> Result<(u64, bool), E> {
        Ok((0, false))
    }

    fn visit_f64<E>(self, _: f64) -> Result<(u64, bool), E> {
        Ok((0, false))
    }

    fn visit_unit<E>(self) -> Result<(u64, bool), E> {
        Ok((0, false))
    }
}

#[cfg(test)]
mod tests {
    use super::super::pairing::{push_bytes, push_long};
    use super::*;

    #[test]
    fn a_header_value_over_the_library_allocation_limit_is_not_read() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("big.avro");
        let schema = br#"{"type":"record","name":"r","fields":[]}"#;
        let pad = vec![b'x'; super::super::MAX_AVRO_ALLOCATION_BYTES + 1];
        let mut bytes = b"Obj\x01".to_vec();
        push_long(&mut bytes, 2);
        for part in [&b"pad"[..], &pad, b"avro.schema", schema] {
            push_bytes(&mut bytes, part);
        }
        push_long(&mut bytes, 0);
        std::fs::write(&path, bytes).unwrap();
        assert!(declared_schema(&path).is_none());
    }

    #[test]
    fn only_record_fields_are_counted() {
        let schema = br#"{"type":"record","name":"r","fields":[{"name":"a","type":"long"}],"fields_extra":[1,2,3],"x":{"fields":[1,2,3,4,5]}}"#;
        assert_eq!(count_fields(schema), Some(1));
        let nested = br#"{"fields":[{"name":"a","type":{"type":"record","name":"n","fields":[{"name":"b","type":"long"},{"name":"c","type":"long"}]}}],"type":"record","name":"r"}"#;
        assert_eq!(count_fields(nested), Some(3));
    }
}
