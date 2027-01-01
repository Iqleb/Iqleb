use serde_json::{Number, Value};

use super::cell::Cell;

pub(super) fn record(buf: &mut Vec<u8>, names: &[String], cells: &[Cell]) -> Result<(), String> {
    map_header(buf, names.len());
    for (name, cell) in names.iter().zip(cells) {
        string(buf, name);
        match cell {
            Cell::Value(value) => value_into(buf, value),
            Cell::Bytes(bytes) => {
                bin_header(buf, bytes.len());
                buf.extend_from_slice(bytes);
            }
            Cell::Instant { seconds, nanos } => instant(buf, *seconds, *nanos),
        }
    }
    Ok(())
}

fn map_header(buf: &mut Vec<u8>, count: usize) {
    match count {
        0..=15 => buf.push(0x80 | count as u8),
        16..=0xffff => {
            buf.push(0xde);
            buf.extend_from_slice(&(count as u16).to_be_bytes());
        }
        _ => {
            buf.push(0xdf);
            buf.extend_from_slice(&(count as u32).to_be_bytes());
        }
    }
}

fn array_header(buf: &mut Vec<u8>, count: usize) {
    match count {
        0..=15 => buf.push(0x90 | count as u8),
        16..=0xffff => {
            buf.push(0xdc);
            buf.extend_from_slice(&(count as u16).to_be_bytes());
        }
        _ => {
            buf.push(0xdd);
            buf.extend_from_slice(&(count as u32).to_be_bytes());
        }
    }
}

fn bin_header(buf: &mut Vec<u8>, count: usize) {
    match count {
        0..=0xff => buf.extend_from_slice(&[0xc4, count as u8]),
        0x100..=0xffff => {
            buf.push(0xc5);
            buf.extend_from_slice(&(count as u16).to_be_bytes());
        }
        _ => {
            buf.push(0xc6);
            buf.extend_from_slice(&(count as u32).to_be_bytes());
        }
    }
}

fn string(buf: &mut Vec<u8>, text: &str) {
    match text.len() {
        0..=31 => buf.push(0xa0 | text.len() as u8),
        32..=0xff => buf.extend_from_slice(&[0xd9, text.len() as u8]),
        0x100..=0xffff => {
            buf.push(0xda);
            buf.extend_from_slice(&(text.len() as u16).to_be_bytes());
        }
        _ => {
            buf.push(0xdb);
            buf.extend_from_slice(&(text.len() as u32).to_be_bytes());
        }
    }
    buf.extend_from_slice(text.as_bytes());
}

fn integer(buf: &mut Vec<u8>, value: i64) {
    match value {
        0..=0x7f => buf.push(value as u8),
        -32..=-1 => buf.push(value as i8 as u8),
        0x80..=0xff => buf.extend_from_slice(&[0xcc, value as u8]),
        0x100..=0xffff => {
            buf.push(0xcd);
            buf.extend_from_slice(&(value as u16).to_be_bytes());
        }
        0x1_0000..=0xffff_ffff => {
            buf.push(0xce);
            buf.extend_from_slice(&(value as u32).to_be_bytes());
        }
        0x1_0000_0000.. => {
            buf.push(0xcf);
            buf.extend_from_slice(&(value as u64).to_be_bytes());
        }
        -128..=-33 => buf.extend_from_slice(&[0xd0, value as i8 as u8]),
        -32_768..=-129 => {
            buf.push(0xd1);
            buf.extend_from_slice(&(value as i16).to_be_bytes());
        }
        -2_147_483_648..=-32_769 => {
            buf.push(0xd2);
            buf.extend_from_slice(&(value as i32).to_be_bytes());
        }
        _ => {
            buf.push(0xd3);
            buf.extend_from_slice(&value.to_be_bytes());
        }
    }
}

fn number(buf: &mut Vec<u8>, number: &Number) {
    if let Some(value) = number.as_i64() {
        integer(buf, value);
    } else if let Some(value) = number.as_u64() {
        buf.push(0xcf);
        buf.extend_from_slice(&value.to_be_bytes());
    } else {
        buf.push(0xcb);
        buf.extend_from_slice(&number.as_f64().unwrap_or(f64::NAN).to_be_bytes());
    }
}

fn instant(buf: &mut Vec<u8>, seconds: i64, nanos: u32) {
    if nanos == 0 && (0..=i64::from(u32::MAX)).contains(&seconds) {
        buf.extend_from_slice(&[0xd6, 0xff]);
        buf.extend_from_slice(&(seconds as u32).to_be_bytes());
    } else if (0..1 << 34).contains(&seconds) {
        buf.extend_from_slice(&[0xd7, 0xff]);
        buf.extend_from_slice(&((u64::from(nanos) << 34) | seconds as u64).to_be_bytes());
    } else {
        buf.extend_from_slice(&[0xc7, 12, 0xff]);
        buf.extend_from_slice(&nanos.to_be_bytes());
        buf.extend_from_slice(&seconds.to_be_bytes());
    }
}

fn value_into(buf: &mut Vec<u8>, value: &Value) {
    match value {
        Value::Null => buf.push(0xc0),
        Value::Bool(false) => buf.push(0xc2),
        Value::Bool(true) => buf.push(0xc3),
        Value::Number(value) => number(buf, value),
        Value::String(text) => string(buf, text),
        Value::Array(items) => {
            array_header(buf, items.len());
            for item in items {
                value_into(buf, item);
            }
        }
        Value::Object(entries) => {
            map_header(buf, entries.len());
            for (key, item) in entries {
                string(buf, key);
                value_into(buf, item);
            }
        }
    }
}
