use chrono::Datelike;
use serde_json::{Number, Value};

use super::cell::Cell;

pub(super) fn record(buf: &mut Vec<u8>, names: &[String], cells: &[Cell]) -> Result<(), String> {
    head(buf, 5, names.len() as u64);
    for (name, cell) in names.iter().zip(cells) {
        text(buf, name);
        match cell {
            Cell::Value(value) => value_into(buf, value),
            Cell::Bytes(bytes) => {
                head(buf, 2, bytes.len() as u64);
                buf.extend_from_slice(bytes);
            }
            Cell::Instant { seconds, nanos } => instant(buf, *seconds, *nanos)?,
        }
    }
    Ok(())
}

fn instant(buf: &mut Vec<u8>, seconds: i64, nanos: u32) -> Result<(), String> {
    if nanos == 0 {
        head(buf, 6, 1);
        integer(buf, seconds);
        return Ok(());
    }
    let epoch = seconds as f64 + f64::from(nanos) / 1e9;
    let micros = i128::from(seconds) * 1_000_000 + i128::from(nanos / 1_000);
    let fraction = (epoch - seconds as f64) * 1e6;
    if nanos.is_multiple_of(1_000)
        && (fraction - f64::from(nanos / 1_000)).abs() < 0.5
        && (epoch * 1e6).round() as i128 == micros
    {
        head(buf, 6, 1);
        float(buf, epoch);
        return Ok(());
    }
    let date = chrono::DateTime::from_timestamp(seconds, nanos)
        .filter(|date| (0..=9999).contains(&date.year()))
        .ok_or_else(|| "a timestamp is outside the range CBOR date-time text can hold".to_string())?
        .to_rfc3339_opts(chrono::SecondsFormat::AutoSi, true);
    head(buf, 6, 0);
    text(buf, &date);
    Ok(())
}

fn head(buf: &mut Vec<u8>, major: u8, value: u64) {
    let major = major << 5;
    match value {
        0..=23 => buf.push(major | value as u8),
        24..=0xff => buf.extend_from_slice(&[major | 24, value as u8]),
        0x100..=0xffff => {
            buf.push(major | 25);
            buf.extend_from_slice(&(value as u16).to_be_bytes());
        }
        0x1_0000..=0xffff_ffff => {
            buf.push(major | 26);
            buf.extend_from_slice(&(value as u32).to_be_bytes());
        }
        _ => {
            buf.push(major | 27);
            buf.extend_from_slice(&value.to_be_bytes());
        }
    }
}

fn text(buf: &mut Vec<u8>, text: &str) {
    head(buf, 3, text.len() as u64);
    buf.extend_from_slice(text.as_bytes());
}

fn integer(buf: &mut Vec<u8>, value: i64) {
    if value >= 0 {
        head(buf, 0, value as u64);
    } else {
        head(buf, 1, (-1 - value) as u64);
    }
}

fn float(buf: &mut Vec<u8>, value: f64) {
    buf.push(0xfb);
    buf.extend_from_slice(&value.to_be_bytes());
}

fn number(buf: &mut Vec<u8>, number: &Number) {
    if let Some(value) = number.as_i64() {
        integer(buf, value);
    } else if let Some(value) = number.as_u64() {
        head(buf, 0, value);
    } else {
        float(buf, number.as_f64().unwrap_or(f64::NAN));
    }
}

fn value_into(buf: &mut Vec<u8>, value: &Value) {
    match value {
        Value::Null => buf.push(0xf6),
        Value::Bool(false) => buf.push(0xf4),
        Value::Bool(true) => buf.push(0xf5),
        Value::Number(value) => number(buf, value),
        Value::String(value) => text(buf, value),
        Value::Array(items) => {
            head(buf, 4, items.len() as u64);
            for item in items {
                value_into(buf, item);
            }
        }
        Value::Object(entries) => {
            head(buf, 5, entries.len() as u64);
            for (key, item) in entries {
                text(buf, key);
                value_into(buf, item);
            }
        }
    }
}
