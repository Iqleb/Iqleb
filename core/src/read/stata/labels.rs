use std::io::Write;

use serde::{Serialize, Serializer};

use super::input::{uint_of, Cursor, Input};
use super::layout::Layout;
use super::text::{decode_field, decode_text};
use crate::read::guard::{charged_vec, Budget};
use crate::IqlebError;

const MAX_ENTRIES: usize = 1_000_000;
const ENTRY_BYTES: u64 = 64;
const TABLE_BYTES: u64 = 384;
const STAGE: &str = "Stata value labels";

pub(super) struct Table {
    pub(super) name: String,
    pub(super) entries: Vec<(i64, String)>,
}

pub(super) fn read_tables(
    input: &mut Input,
    layout: &Layout,
    budget: &Budget,
) -> Result<Vec<Table>, IqlebError> {
    let (start, end) = layout.labels;
    let bytes = input.read(start, end.saturating_sub(start))?;
    let mut cursor = Cursor::new(&bytes, layout.big_endian);
    let name_width = if layout.utf8 { 129 } else { 33 };
    let mut tables = Vec::new();
    let mut total = 0usize;
    loop {
        if layout.xml {
            let rest = &bytes[cursor.position()..];
            if rest.starts_with(b"</value_labels>") || rest.is_empty() {
                break;
            }
            cursor
                .tag("<lbl>")
                .ok_or_else(|| input.damaged("value label section"))?;
        } else if cursor.position() >= bytes.len() {
            break;
        }
        let damaged = || input.damaged("value label section");
        let len = cursor.uint(4).ok_or_else(damaged)? as usize;
        let body = cursor.take(name_width + 3 + len).ok_or_else(damaged)?;
        if layout.xml {
            cursor.tag("</lbl>").ok_or_else(damaged)?;
        }
        budget.keep(STAGE, TABLE_BYTES)?;
        let table =
            parse_table(body, layout, name_width, &mut total, budget)?.ok_or_else(damaged)?;
        tables.push(table);
    }
    Ok(tables)
}

fn parse_table(
    body: &[u8],
    layout: &Layout,
    name_width: usize,
    total: &mut usize,
    budget: &Budget,
) -> Result<Option<Table>, IqlebError> {
    let Some((name, codes, text)) = split_table(body, layout, name_width, total) else {
        return Ok(None);
    };
    let (offsets, values) = codes.split_at(codes.len() / 2);
    budget.keep(STAGE, codes.len() as u64 / 8 * ENTRY_BYTES)?;
    let widest = if layout.utf8 { 1 } else { 3 };
    let mut entries = Vec::with_capacity((codes.len() / 8).min(MAX_ENTRIES));
    let ((offsets, _), (values, _)) = (offsets.as_chunks::<4>(), values.as_chunks::<4>());
    for (offset, value) in offsets.iter().zip(values) {
        let Some(label) = text.get(uint_of(offset, layout.big_endian) as usize..) else {
            return Ok(None);
        };
        let len = label.iter().position(|&b| b == 0).unwrap_or(label.len());
        budget.keep(STAGE, len as u64 * widest)?;
        let Some(label) = decode_text(&label[..len], layout.utf8) else {
            return Ok(None);
        };
        let value = uint_of(value, layout.big_endian) as u32 as i32;
        entries.push((i64::from(value), label));
    }
    Ok(Some(Table { name, entries }))
}

fn split_table<'a>(
    body: &'a [u8],
    layout: &Layout,
    name_width: usize,
    total: &mut usize,
) -> Option<(String, &'a [u8], &'a [u8])> {
    let name = decode_field(body.get(..name_width)?, layout.utf8)?;
    let mut cursor = Cursor::new(body.get(name_width + 3..)?, layout.big_endian);
    let count = cursor.uint(4)? as usize;
    let text_len = cursor.uint(4)? as usize;
    *total = total.checked_add(count)?;
    if *total > MAX_ENTRIES {
        return None;
    }
    Some((name, cursor.take(count * 8)?, cursor.take(text_len)?))
}

pub(super) fn value_key(value: i64) -> String {
    match value {
        2_147_483_621 => ".".to_owned(),
        2_147_483_622..=2_147_483_647 => {
            format!(".{}", char::from(b'a' + (value - 2_147_483_622) as u8))
        }
        _ => value.to_string(),
    }
}

struct Labels<'a>(&'a [(i64, String)]);

impl Serialize for Labels<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_map(
            self.0
                .iter()
                .map(|(value, label)| (value_key(*value), label)),
        )
    }
}

struct Length(usize);

impl Write for Length {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0 += bytes.len();
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

pub(super) fn as_json(entries: &[(i64, String)], budget: &Budget) -> Result<String, IqlebError> {
    let mut length = Length(0);
    serde_json::to_writer(&mut length, &Labels(entries)).expect("counting cannot fail");
    let mut json =
        charged_vec(budget, STAGE, length.0 as u64)?.keep_charged_for_the_whole_conversion();
    serde_json::to_writer(&mut json, &Labels(entries)).expect("writing to memory cannot fail");
    Ok(String::from_utf8(json).expect("JSON is UTF-8"))
}
