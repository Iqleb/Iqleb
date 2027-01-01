use std::borrow::Cow;
use std::collections::HashSet;

use super::super::error::{CodecError, StructureLimit};
use super::super::limits::StructureGuard;
use super::super::stream::Chapter;
use super::boxes::{children, find, put, put_full, step, Cursor, FourCc};

const ITUNES: [(&FourCc, &str); 14] = [
    (b"\xA9nam", "title"),
    (b"\xA9ART", "artist"),
    (b"\xA9alb", "album"),
    (b"\xA9cmt", "comment"),
    (b"\xA9day", "date"),
    (b"\xA9gen", "genre"),
    (b"\xA9too", "encoder"),
    (b"\xA9swr", "encoder"),
    (b"desc", "description"),
    (b"cprt", "copyright"),
    (b"\xA9wrt", "composer"),
    (b"aART", "album_artist"),
    (b"\xA9grp", "grouping"),
    (b"\xA9lyr", "lyrics"),
];

const LOCATION: &str = "location";
const FREEFORM_MEAN: &str = "com.apple.iTunes";
pub(super) const FIELD_COPIES: usize = 7;

type Field = (String, String);

pub(super) struct FieldBudget {
    pub held: usize,
    pub limit: usize,
}

impl FieldBudget {
    fn field(&mut self, name: &str, value: Cow<'_, str>) -> Result<Field, CodecError> {
        let bytes = std::mem::size_of::<Field>() + name.len() + value.len();
        self.held = self.held.saturating_add(bytes.saturating_mul(FIELD_COPIES));
        if self.held > self.limit {
            return Err(CodecError::Limit(StructureLimit::Memory {
                bytes: self.held,
                budget: self.limit,
            }));
        }
        Ok((name.to_string(), value.into_owned()))
    }
}

fn text_value<'a>(
    item: &'a [u8],
    guard: &mut StructureGuard,
) -> Result<Option<Cow<'a, str>>, CodecError> {
    let Some(data) = find(item, b"data", guard)? else {
        return Ok(None);
    };
    let mut c = Cursor::new(data);
    let kind = c.u32()? & 0x00FF_FFFF;
    c.u32()?;
    Ok((kind == 1).then(|| String::from_utf8_lossy(c.rest())))
}

fn friendly(kind: &FourCc) -> Option<&'static str> {
    ITUNES
        .iter()
        .find(|(code, _)| *code == kind)
        .map(|(_, name)| *name)
}

pub(super) fn read_meta(
    body: &[u8],
    guard: &mut StructureGuard,
    budget: &mut FieldBudget,
) -> Result<Vec<Field>, CodecError> {
    let body = if body.get(4..8) == Some(b"hdlr") {
        body
    } else {
        body.get(4..).unwrap_or_default()
    };
    let mut keys: Vec<&[u8]> = Vec::new();
    let mut fields = Vec::new();
    if let Some(table) = find(body, b"keys", guard)? {
        let mut c = Cursor::new(table);
        c.full_box()?;
        let count = c.count(8)?;
        for _ in 0..count {
            let size = c.u32()? as usize;
            c.u32()?;
            keys.push(c.bytes(size.saturating_sub(8))?);
        }
    }
    let Some(ilst) = find(body, b"ilst", guard)? else {
        return Ok(fields);
    };
    children(ilst, guard, |kind, item, guard| {
        let Some(value) = text_value(item, guard)? else {
            return Ok(());
        };
        let name = if &kind == b"----" {
            find(item, b"name", guard)?
                .and_then(|name| name.get(4..))
                .map(String::from_utf8_lossy)
        } else if let Some(name) = friendly(&kind) {
            Some(Cow::Borrowed(name))
        } else if !keys.is_empty() {
            let index = u32::from_be_bytes(kind) as usize;
            index
                .checked_sub(1)
                .and_then(|i| keys.get(i))
                .copied()
                .map(String::from_utf8_lossy)
        } else {
            Some(Cow::Owned(String::from_utf8_lossy(&kind).into_owned()))
        };
        if let Some(name) = name {
            fields.push(budget.field(&name, value)?);
        }
        Ok(())
    })?;
    Ok(fields)
}

fn location(item: &[u8]) -> Result<String, CodecError> {
    let mut c = Cursor::new(item);
    c.full_box()?;
    c.u16()?;
    let rest = c.rest();
    let place = if let Some(wide) = rest.strip_prefix(b"\xFE\xFF") {
        let units = wide
            .as_chunks::<2>()
            .0
            .iter()
            .map(|unit| u16::from_be_bytes(*unit))
            .take_while(|unit| *unit != 0);
        c.skip(units.clone().count() * 2 + 4)?;
        Cow::Owned(
            char::decode_utf16(units)
                .map(|found| found.unwrap_or(char::REPLACEMENT_CHARACTER))
                .collect(),
        )
    } else {
        let text = rest.split(|byte| *byte == 0).next().unwrap_or_default();
        c.skip(text.len() + 1)?;
        String::from_utf8_lossy(text)
    };
    c.u8()?;
    let mut degrees = || c.i32().map(|fixed| f64::from(fixed) / 65536.0);
    let (longitude, latitude, altitude) = (degrees()?, degrees()?, degrees()?);
    let height = (altitude * 1000.0).round() / 1000.0;
    let height = if height == 0.0 {
        String::new()
    } else {
        format!("{height:+}")
    };
    Ok(format!(
        "{latitude:+09.5}{longitude:+010.5}{height}/{place}"
    ))
}

pub(super) type Udta<'a> = (Vec<Field>, Option<&'a [u8]>);

pub(super) fn read_udta<'a>(
    body: &'a [u8],
    guard: &mut StructureGuard,
    budget: &mut FieldBudget,
) -> Result<Udta<'a>, CodecError> {
    let mut fields = Vec::new();
    let mut chpl = None;
    let mut meta = None;
    children(body, guard, |kind, item, _| {
        match (&kind, kind[0]) {
            (b"chpl", _) => chpl = Some(item),
            (b"meta", _) => meta = Some(item),
            (b"loci", _) => fields.push(budget.field(LOCATION, location(item)?.into())?),
            (_, 0xA9) => {
                let mut c = Cursor::new(item);
                let len = usize::from(c.u16()?);
                c.u16()?;
                let name = friendly(&kind).or((&kind == b"\xA9xyz").then_some(LOCATION));
                if let (Some(name), Ok(text)) = (name, c.bytes(len)) {
                    fields.push(budget.field(name, String::from_utf8_lossy(text))?);
                }
            }
            _ => {}
        }
        Ok(())
    })?;
    if let Some(meta) = meta {
        let mut seen: HashSet<String> = fields.iter().map(|(name, _)| name.clone()).collect();
        for field in read_meta(meta, guard, budget)? {
            step();
            if !seen.contains(&field.0) {
                seen.insert(field.0.clone());
                fields.push(field);
            }
        }
    }
    Ok((fields, chpl))
}

fn data_box(out: &mut Vec<u8>, value: &str) {
    put(out, b"data", |out| {
        out.extend_from_slice(&1_u32.to_be_bytes());
        out.extend_from_slice(&0_u32.to_be_bytes());
        out.extend_from_slice(value.as_bytes());
    });
}

fn handler(out: &mut Vec<u8>, kind: &FourCc) {
    put_full(out, b"hdlr", 0, 0, |out| {
        out.extend_from_slice(&[0; 4]);
        out.extend_from_slice(kind);
        out.extend_from_slice(if kind == b"mdir" { b"appl" } else { &[0; 4] });
        out.extend_from_slice(&[0; 9]);
    });
}

pub(super) fn write_udta(
    out: &mut Vec<u8>,
    metadata: &[(String, String)],
    chapters: &[Chapter],
    quicktime: bool,
) {
    if metadata.is_empty() && chapters.is_empty() {
        return;
    }
    put(out, b"udta", |out| {
        if !chapters.is_empty() {
            put_full(out, b"chpl", 1, 0, |out| {
                out.extend_from_slice(&[0; 4]);
                let chapters = &chapters[..chapters.len().min(255)];
                out.push(chapters.len() as u8);
                for chapter in chapters {
                    out.extend_from_slice(&(chapter.start_micros.saturating_mul(10)).to_be_bytes());
                    let title = chapter.title.as_deref().unwrap_or_default();
                    let mut end = title.len().min(255);
                    while !title.is_char_boundary(end) {
                        end -= 1;
                    }
                    out.push(end as u8);
                    out.extend_from_slice(&title.as_bytes()[..end]);
                }
            });
        }
        if !metadata.is_empty() && !quicktime {
            put_full(out, b"meta", 0, 0, |out| {
                handler(out, b"mdir");
                put(out, b"ilst", |out| {
                    for (name, value) in metadata {
                        match ITUNES.iter().find(|(_, friendly)| friendly == name) {
                            Some((code, _)) => put(out, code, |out| data_box(out, value)),
                            None => put(out, b"----", |out| {
                                put_full(out, b"mean", 0, 0, |out| {
                                    out.extend_from_slice(FREEFORM_MEAN.as_bytes());
                                });
                                put_full(out, b"name", 0, 0, |out| {
                                    out.extend_from_slice(name.as_bytes());
                                });
                                data_box(out, value);
                            }),
                        }
                    }
                });
            });
        }
    });
}

pub(super) fn write_quicktime_meta(out: &mut Vec<u8>, metadata: &[(String, String)]) {
    if metadata.is_empty() {
        return;
    }
    put(out, b"meta", |out| {
        handler(out, b"mdta");
        put_full(out, b"keys", 0, 0, |out| {
            out.extend_from_slice(&(metadata.len() as u32).to_be_bytes());
            for (name, _) in metadata {
                out.extend_from_slice(&(name.len() as u32 + 8).to_be_bytes());
                out.extend_from_slice(b"mdta");
                out.extend_from_slice(name.as_bytes());
            }
        });
        put(out, b"ilst", |out| {
            for (index, (_, value)) in metadata.iter().enumerate() {
                put(out, &(index as u32 + 1).to_be_bytes(), |out| {
                    data_box(out, value)
                });
            }
        });
    });
}

#[cfg(test)]
mod tests;
