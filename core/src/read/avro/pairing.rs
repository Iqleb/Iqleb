use std::fs::File;
use std::io::{BufReader, Cursor, Read, Seek};

use apache_avro::Schema;
use serde_json::Value;

use super::names;
use super::width::{read_bytes, read_long};
use super::MAX_AVRO_ALLOCATION_BYTES;

pub(super) type Input = std::io::Chain<Cursor<Vec<u8>>, BufReader<File>>;

const MAGIC: &[u8] = b"Obj\x01";
const MAX_HEADER_ENTRIES: usize = 1024;

pub(super) fn open(file: File) -> (Input, Option<Schema>) {
    let mut reader = BufReader::new(file);
    match rewritten(&mut reader) {
        Some((header, declared)) => (Cursor::new(header).chain(reader), Some(declared)),
        None => {
            let _ = reader.rewind();
            (Cursor::new(Vec::new()).chain(reader), None)
        }
    }
}

fn rewritten(reader: &mut BufReader<File>) -> Option<(Vec<u8>, Schema)> {
    let mut magic = [0u8; 4];
    reader.read_exact(&mut magic).ok()?;
    if magic != MAGIC {
        return None;
    }
    let limit = MAX_AVRO_ALLOCATION_BYTES as u64;
    let mut entries = Vec::new();
    let mut total = 0u64;
    loop {
        let mut count = read_long(reader)?;
        if count == 0 {
            break;
        }
        if count < 0 {
            read_long(reader)?;
            count = count.checked_neg()?;
        }
        if entries.len().saturating_add(usize::try_from(count).ok()?) > MAX_HEADER_ENTRIES {
            return None;
        }
        for _ in 0..count {
            let entry = (read_bytes(reader, limit)?, read_bytes(reader, limit)?);
            total = total.checked_add(entry.0.len() as u64 + entry.1.len() as u64)?;
            if total > limit {
                return None;
            }
            entries.push(entry);
        }
    }
    let mut sync = [0u8; 16];
    reader.read_exact(&mut sync).ok()?;

    let entry = entries.iter_mut().find(|(key, _)| key == b"avro.schema")?;
    let text = std::str::from_utf8(&entry.1).ok()?;
    let dollar = text.contains('$') && Schema::parse_str(text).is_err();
    let mut json = if dollar {
        names::escape(serde_json::from_str(text).ok()?)
    } else if text.contains("uuid") {
        serde_json::from_str::<Value>(text).ok()?
    } else {
        return None;
    };
    let mut planned = json.clone();
    let mismatched = neutralize(&mut json, &["bytes", "string"]);
    if !(mismatched | dollar) {
        return None;
    }
    neutralize(&mut planned, &["bytes"]);
    let declared = Schema::parse_str(&serde_json::to_string(&planned).ok()?).ok()?;
    let plain = serde_json::to_string(&json).ok()?;
    Schema::parse_str(&plain).ok()?;
    entry.1 = plain.into_bytes();

    let mut header = MAGIC.to_vec();
    push_long(&mut header, entries.len() as i64);
    for (key, value) in &entries {
        push_bytes(&mut header, key);
        push_bytes(&mut header, value);
    }
    push_long(&mut header, 0);
    header.extend(sync);
    Some((header, declared))
}

fn neutralize(json: &mut Value, kinds: &[&str]) -> bool {
    match json {
        Value::Object(map) => {
            let mut changed = false;
            let mismatched = matches!(map.get("type"), Some(Value::String(kind)) if kinds.contains(&kind.as_str()))
                && matches!(map.get("logicalType"), Some(Value::String(logical)) if logical == "uuid");
            if mismatched {
                map.shift_remove("logicalType");
                changed = true;
            }
            map.values_mut()
                .fold(changed, |changed, value| neutralize(value, kinds) | changed)
        }
        Value::Array(items) => items
            .iter_mut()
            .fold(false, |changed, value| neutralize(value, kinds) | changed),
        _ => false,
    }
}

pub(super) fn push_long(bytes: &mut Vec<u8>, value: i64) {
    let mut rest = ((value << 1) ^ (value >> 63)) as u64;
    loop {
        let byte = (rest & 0x7f) as u8;
        rest >>= 7;
        if rest == 0 {
            bytes.push(byte);
            return;
        }
        bytes.push(byte | 0x80);
    }
}

pub(super) fn push_bytes(bytes: &mut Vec<u8>, value: &[u8]) {
    push_long(bytes, value.len() as i64);
    bytes.extend(value);
}
