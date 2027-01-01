use super::ranges::{push, uint, ValueRange};

const NAMES: &str = "footer column name text with no checksum";
const BODY: &str = "page body, values or codec bytes, with no checksum";
const DEPTH: usize = 16;

enum Value {
    Number(i64),
    Bytes(usize, usize),
    List(Vec<Value>),
    Struct(Vec<(i64, Value)>),
}

impl Value {
    fn field(&self, id: i64) -> Option<&Value> {
        match self {
            Value::Struct(fields) => fields.iter().find(|(at, _)| *at == id).map(|(_, v)| v),
            _ => None,
        }
    }

    fn number(&self, id: i64) -> Option<i64> {
        match self.field(id)? {
            Value::Number(value) => Some(*value),
            _ => None,
        }
    }

    fn items(&self, id: i64) -> &[Value] {
        match self.field(id) {
            Some(Value::List(items)) => items,
            _ => &[],
        }
    }
}

fn varint(data: &[u8], at: &mut usize) -> Option<u64> {
    let mut value = 0u64;
    for shift in (0..64).step_by(7) {
        let byte = *data.get(*at)?;
        *at += 1;
        value |= u64::from(byte & 0x7F) << shift;
        if byte < 0x80 {
            return Some(value);
        }
    }
    None
}

fn zigzag(data: &[u8], at: &mut usize) -> Option<i64> {
    let raw = varint(data, at)?;
    Some((raw >> 1) as i64 ^ -((raw & 1) as i64))
}

fn value(data: &[u8], at: &mut usize, kind: u8, depth: usize, in_list: bool) -> Option<Value> {
    if depth > DEPTH {
        return None;
    }
    Some(match kind {
        1 | 2 if !in_list => Value::Number(i64::from(kind == 1)),
        1..=3 => {
            let byte = *data.get(*at)?;
            *at += 1;
            Value::Number(i64::from(byte as i8))
        }
        4..=6 => Value::Number(zigzag(data, at)?),
        7 => {
            *at = at.checked_add(8).filter(|end| *end <= data.len())?;
            Value::Number(0)
        }
        8 => {
            let length = varint(data, at)? as usize;
            let start = *at;
            *at = start.checked_add(length).filter(|end| *end <= data.len())?;
            Value::Bytes(start, length)
        }
        9 | 10 => {
            let header = *data.get(*at)?;
            *at += 1;
            let mut size = usize::from(header >> 4);
            if size == 15 {
                size = varint(data, at)? as usize;
            }
            if size > data.len() {
                return None;
            }
            let mut items = Vec::with_capacity(size);
            for _ in 0..size {
                items.push(value(data, at, header & 15, depth + 1, true)?);
            }
            Value::List(items)
        }
        12 => {
            let mut fields = Vec::new();
            let mut previous = 0i64;
            loop {
                let header = *data.get(*at)?;
                *at += 1;
                if header == 0 {
                    break Value::Struct(fields);
                }
                previous = match header >> 4 {
                    0 => zigzag(data, at)?,
                    delta => previous + i64::from(delta),
                };
                fields.push((previous, value(data, at, header & 15, depth + 1, false)?));
            }
        }
        _ => return None,
    })
}

fn names(footer: &Value, total: usize, found: &mut Vec<ValueRange>) {
    for element in footer.items(2) {
        if let Some(Value::Bytes(start, length)) = element.field(4) {
            push(found, *start, *length, total, NAMES);
        }
    }
}

fn pages(bytes: &[u8], start: usize, end: usize, found: &mut Vec<ValueRange>) -> Option<()> {
    let total = bytes.len();
    let mut at = start;
    while at < end {
        let header = value(bytes, &mut at, 12, 0, false)?;
        let body = usize::try_from(header.number(3)?).ok()?;
        push(found, at, body, total, BODY);
        at = at.checked_add(body)?;
    }
    Some(())
}

pub(super) fn parquet(bytes: &[u8], found: &mut Vec<ValueRange>) -> Option<()> {
    let total = bytes.len();
    let footer_start = total
        .checked_sub(8)?
        .checked_sub(uint(bytes, total - 8, 4, false)? as usize)?;
    let mut at = footer_start;
    let footer = value(bytes, &mut at, 12, 0, false)?;
    names(&footer, total, found);
    for group in footer.items(4) {
        for chunk in group.items(1) {
            let Some(meta) = chunk.field(3) else { continue };
            let start = [11, 9]
                .iter()
                .filter_map(|id| meta.number(*id))
                .filter(|offset| *offset > 0)
                .min()?;
            let start = usize::try_from(start).ok()?;
            let size = usize::try_from(meta.number(7)?).ok()?;
            pages(
                bytes,
                start,
                start.checked_add(size)?.min(footer_start),
                found,
            );
        }
    }
    Some(())
}
