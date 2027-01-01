use serde_json::Value;

use super::cell::Cell;
use crate::note::columns::counted_columns_note;
use crate::note::NoteKind;
use crate::read::dimensions::counted;
use crate::Note;

const NANOS_PER_MILLI: u32 = 1_000_000;

pub(super) fn truncates(cell: &Cell) -> bool {
    matches!(cell, Cell::Instant { nanos, .. } if nanos % NANOS_PER_MILLI != 0)
}

pub(super) fn truncation_note(names: &[String], counts: Vec<u64>) -> Option<Note> {
    let affected: Vec<(String, u64)> = names
        .iter()
        .cloned()
        .zip(counts)
        .filter(|(_, count)| *count > 0)
        .collect();
    counted_columns_note(affected, NoteKind::TimestampPrecision, |total, listed| {
        format!(
            "Cut {} to the millisecond in {listed} — a BSON datetime holds no smaller unit.",
            counted(total, "timestamp")
        )
    })
}

pub(super) fn record(buf: &mut Vec<u8>, names: &[String], cells: &[Cell]) -> Result<(), String> {
    let start = begin(buf);
    for (name, cell) in names.iter().zip(cells) {
        match cell {
            Cell::Value(value) => element(buf, name, value)?,
            Cell::Bytes(bytes) => {
                header(buf, 0x05, name)?;
                buf.extend_from_slice(&(bytes.len() as i32).to_le_bytes());
                buf.push(0);
                buf.extend_from_slice(bytes);
            }
            Cell::Instant { seconds, nanos } => {
                header(buf, 0x09, name)?;
                let millis = seconds
                    .checked_mul(1_000)
                    .and_then(|millis| millis.checked_add(i64::from(nanos / NANOS_PER_MILLI)))
                    .ok_or_else(|| {
                        format!("the timestamp in '{name}' is outside the BSON datetime range")
                    })?;
                buf.extend_from_slice(&millis.to_le_bytes());
            }
        }
    }
    end(buf, start);
    Ok(())
}

fn begin(buf: &mut Vec<u8>) -> usize {
    let start = buf.len();
    buf.extend_from_slice(&[0; 4]);
    start
}

fn end(buf: &mut Vec<u8>, start: usize) {
    buf.push(0);
    let length = (buf.len() - start) as i32;
    buf[start..start + 4].copy_from_slice(&length.to_le_bytes());
}

fn header(buf: &mut Vec<u8>, kind: u8, name: &str) -> Result<(), String> {
    if name.contains('\0') {
        return Err(format!(
            "the name '{}' contains a NUL byte, which BSON names cannot hold",
            name.escape_debug()
        ));
    }
    buf.push(kind);
    buf.extend_from_slice(name.as_bytes());
    buf.push(0);
    Ok(())
}

fn string(buf: &mut Vec<u8>, text: &str) {
    buf.extend_from_slice(&(text.len() as i32 + 1).to_le_bytes());
    buf.extend_from_slice(text.as_bytes());
    buf.push(0);
}

fn element(buf: &mut Vec<u8>, name: &str, value: &Value) -> Result<(), String> {
    match value {
        Value::Null => header(buf, 0x0a, name)?,
        Value::Bool(flag) => {
            header(buf, 0x08, name)?;
            buf.push(u8::from(*flag));
        }
        Value::Number(number) => match (number.as_i64(), number.as_u64()) {
            (Some(value), _) => match i32::try_from(value) {
                Ok(value) => {
                    header(buf, 0x10, name)?;
                    buf.extend_from_slice(&value.to_le_bytes());
                }
                Err(_) => {
                    header(buf, 0x12, name)?;
                    buf.extend_from_slice(&value.to_le_bytes());
                }
            },
            (None, Some(value)) => {
                header(buf, 0x02, name)?;
                string(buf, &value.to_string());
            }
            (None, None) => {
                header(buf, 0x01, name)?;
                buf.extend_from_slice(&number.as_f64().unwrap_or(f64::NAN).to_le_bytes());
            }
        },
        Value::String(text) => {
            header(buf, 0x02, name)?;
            string(buf, text);
        }
        Value::Array(items) => {
            header(buf, 0x04, name)?;
            let start = begin(buf);
            for (index, item) in items.iter().enumerate() {
                element(buf, &index.to_string(), item)?;
            }
            end(buf, start);
        }
        Value::Object(entries) => {
            header(buf, 0x03, name)?;
            let start = begin(buf);
            for (key, item) in entries {
                element(buf, key, item)?;
            }
            end(buf, start);
        }
    }
    Ok(())
}
