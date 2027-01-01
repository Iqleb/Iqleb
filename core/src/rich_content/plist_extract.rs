use std::collections::{BTreeMap, HashSet};

use quick_xml::events::Event;
use quick_xml::Reader;

use super::text_clipping::TextClippingReadError as ReadError;
use crate::document_security::reference_text;

pub(super) const MAX_PLIST_OBJECTS: usize = 4_096;
pub(super) const MAX_PLIST_DEPTH: usize = 8;
pub(super) const MAX_PLIST_PAYLOAD_BYTES: usize = 32 * 1024 * 1024;
pub(super) const MAX_PLIST_KEY_BYTES: usize = 1_024;
pub(super) const MAX_PLIST_TOTAL_BYTES: usize = 32 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum PlistValue {
    Text(String),
    Data(Vec<u8>),
}

impl PlistValue {
    pub(super) fn as_bytes(&self) -> &[u8] {
        match self {
            Self::Text(text) => text.as_bytes(),
            Self::Data(bytes) => bytes,
        }
    }
}

#[derive(Default)]
pub(super) struct PlistFlavors {
    pub(super) entries: BTreeMap<String, PlistValue>,
    pub(super) ignored_count: usize,
}

const KNOWN_TEXT_KEYS: &[&str] = &[
    "public.rtf",
    "public.html",
    "public.utf8-plain-text",
    "public.utf16-plain-text",
    "public.utf16-external-plain-text",
    "public.plain-text",
    "com.apple.traditional-mac-plain-text",
];

pub(crate) fn is_xml_plist_prefix(bytes: &[u8]) -> bool {
    let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    let trimmed = bytes
        .iter()
        .position(|b| !b.is_ascii_whitespace())
        .map_or(&[][..], |idx| &bytes[idx..]);
    trimmed.starts_with(b"<?xml") || trimmed.starts_with(b"<plist")
}

fn is_text_flavor(key: &str) -> bool {
    KNOWN_TEXT_KEYS.contains(&key)
}

fn record_flavor(
    out: &mut PlistFlavors,
    total_bytes: &mut usize,
    key: String,
    payload: PlistValue,
) -> Result<(), ReadError> {
    if is_text_flavor(&key) {
        if !payload.as_bytes().is_empty() && !out.entries.contains_key(&key) {
            *total_bytes = total_bytes
                .checked_add(payload.as_bytes().len())
                .filter(|&sum| sum <= MAX_PLIST_PAYLOAD_BYTES)
                .ok_or(ReadError::LimitExceeded {
                    resource: "plist bytes",
                    limit: MAX_PLIST_PAYLOAD_BYTES,
                })?;
            out.entries.insert(key, payload);
        }
    } else {
        record_ignored_key(out, &key);
    }
    Ok(())
}

fn record_ignored_key(out: &mut PlistFlavors, key: &str) {
    if !key.is_empty() && key != "UTI-Data" && key != "OSType-Data" {
        out.ignored_count = out.ignored_count.saturating_add(1);
    }
}

fn read_be_u64(bytes: &[u8], width: usize) -> Option<u64> {
    if width == 0 || width > 8 || bytes.len() < width {
        return None;
    }
    let mut value = 0u64;
    for &byte in &bytes[..width] {
        value = (value << 8) | u64::from(byte);
    }
    Some(value)
}

struct Bplist<'a> {
    bytes: &'a [u8],
    offset_table_start: usize,
    offset_size: usize,
    ref_size: usize,
    num_objects: usize,
    visited: usize,
    total_bytes: usize,
    decoded_bytes: usize,
    visited_dicts: HashSet<usize>,
    active_dicts: HashSet<usize>,
}

impl<'a> Bplist<'a> {
    fn new(bytes: &'a [u8]) -> Result<(Self, usize), ReadError> {
        if bytes.len() < 40 || !bytes.starts_with(b"bplist00") {
            return Err(ReadError::Malformed("invalid binary plist header"));
        }
        let trailer = &bytes[bytes.len() - 32..];
        let offset_size = usize::from(trailer[6]);
        let ref_size = usize::from(trailer[7]);
        let num_objects_u64 = read_be_u64(&trailer[8..16], 8)
            .ok_or(ReadError::Malformed("invalid binary plist object count"))?;
        let top_object_u64 = read_be_u64(&trailer[16..24], 8)
            .ok_or(ReadError::Malformed("invalid binary plist root index"))?;
        let offset_table_u64 = read_be_u64(&trailer[24..32], 8)
            .ok_or(ReadError::Malformed("invalid binary plist offset table"))?;
        if offset_size == 0 || offset_size > 8 || ref_size == 0 || ref_size > 8 {
            return Err(ReadError::Malformed("invalid binary plist trailer widths"));
        }
        if num_objects_u64 == 0 {
            return Err(ReadError::Malformed("empty binary plist object table"));
        }
        let num_objects = usize::try_from(num_objects_u64)
            .ok()
            .filter(|&n| n <= MAX_PLIST_OBJECTS)
            .ok_or(ReadError::LimitExceeded {
                resource: "plist objects",
                limit: MAX_PLIST_OBJECTS,
            })?;
        let top_object = usize::try_from(top_object_u64)
            .ok()
            .filter(|&idx| idx < num_objects)
            .ok_or(ReadError::Malformed("root object index out of range"))?;
        let offset_table_start = usize::try_from(offset_table_u64)
            .map_err(|_| ReadError::Malformed("offset table out of range"))?;
        let table_bytes = num_objects
            .checked_mul(offset_size)
            .ok_or(ReadError::Malformed("offset table overflow"))?;
        let table_end = offset_table_start
            .checked_add(table_bytes)
            .ok_or(ReadError::Malformed("offset table overflow"))?;
        let body_end = bytes.len() - 32;
        if offset_table_start < 8 || table_end > body_end {
            return Err(ReadError::Malformed("offset table outside binary plist"));
        }
        Ok((
            Self {
                bytes,
                offset_table_start,
                offset_size,
                ref_size,
                num_objects,
                visited: 0,
                total_bytes: 0,
                decoded_bytes: 0,
                visited_dicts: HashSet::new(),
                active_dicts: HashSet::new(),
            },
            top_object,
        ))
    }

    fn object_offset(&self, index: usize) -> Result<usize, ReadError> {
        if index >= self.num_objects {
            return Err(ReadError::Malformed("object reference out of range"));
        }
        let start = self.offset_table_start + index * self.offset_size;
        let offset = read_be_u64(&self.bytes[start..], self.offset_size)
            .ok_or(ReadError::Malformed("truncated offset entry"))?;
        let offset =
            usize::try_from(offset).map_err(|_| ReadError::Malformed("object offset overflow"))?;
        if offset < 8 || offset >= self.offset_table_start {
            return Err(ReadError::Malformed("object offset outside payload"));
        }
        Ok(offset)
    }

    fn read_length(&self, marker_low: u8, pos: usize) -> Result<(usize, usize), ReadError> {
        if marker_low < 0x0f {
            return Ok((usize::from(marker_low), pos));
        }
        let int_marker = *self
            .bytes
            .get(pos)
            .ok_or(ReadError::Malformed("truncated length marker"))?;
        if (int_marker & 0xf0) != 0x10 {
            return Err(ReadError::Malformed("expected integer length marker"));
        }
        let exp = int_marker & 0x0f;
        if exp > 3 {
            return Err(ReadError::Malformed("unsupported integer length width"));
        }
        let width = 1usize << exp;
        let start = pos + 1;
        let end = start
            .checked_add(width)
            .filter(|&e| e <= self.offset_table_start)
            .ok_or(ReadError::Malformed("truncated integer length"))?;
        let len = read_be_u64(&self.bytes[start..end], width)
            .ok_or(ReadError::Malformed("invalid integer length"))?;
        let len = usize::try_from(len).map_err(|_| ReadError::Malformed("length overflow"))?;
        Ok((len, end))
    }

    fn read_ref(&self, pos: usize) -> Result<usize, ReadError> {
        let end = pos
            .checked_add(self.ref_size)
            .filter(|&e| e <= self.offset_table_start)
            .ok_or(ReadError::Malformed("truncated object reference"))?;
        let idx = read_be_u64(&self.bytes[pos..end], self.ref_size)
            .ok_or(ReadError::Malformed("invalid object reference"))?;
        usize::try_from(idx).map_err(|_| ReadError::Malformed("object reference overflow"))
    }

    fn charge_decoded(&mut self, len: usize) -> Result<(), ReadError> {
        self.decoded_bytes = self
            .decoded_bytes
            .checked_add(len)
            .filter(|&sum| sum <= MAX_PLIST_TOTAL_BYTES)
            .ok_or(ReadError::LimitExceeded {
                resource: "plist bytes",
                limit: MAX_PLIST_TOTAL_BYTES,
            })?;
        Ok(())
    }

    fn read_key_string(&self, index: usize) -> Result<Option<String>, ReadError> {
        self.read_string_with_limit(index, MAX_PLIST_KEY_BYTES, "plist key")
    }

    fn read_string_with_limit(
        &self,
        index: usize,
        max_bytes: usize,
        resource: &'static str,
    ) -> Result<Option<String>, ReadError> {
        let pos = self.object_offset(index)?;
        let marker = *self
            .bytes
            .get(pos)
            .ok_or(ReadError::Malformed("truncated string"))?;
        let kind = marker >> 4;
        if kind != 0x05 && kind != 0x06 && kind != 0x07 {
            return Ok(None);
        }
        let (count, data_start) = self.read_length(marker & 0x0f, pos + 1)?;
        let byte_len = if kind == 0x06 {
            count
                .checked_mul(2)
                .ok_or(ReadError::Malformed("UTF-16 string overflow"))?
        } else {
            count
        };
        if byte_len > max_bytes {
            return Err(ReadError::LimitExceeded {
                resource,
                limit: max_bytes,
            });
        }
        let data_end = data_start
            .checked_add(byte_len)
            .filter(|&e| e <= self.offset_table_start)
            .ok_or(ReadError::Malformed("truncated string payload"))?;
        let slice = &self.bytes[data_start..data_end];
        if kind == 0x05 || kind == 0x07 {
            Ok(Some(String::from_utf8_lossy(slice).into_owned()))
        } else {
            let units = slice
                .as_chunks::<2>()
                .0
                .iter()
                .map(|pair| u16::from_be_bytes(*pair));
            Ok(Some(
                char::decode_utf16(units)
                    .map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER))
                    .collect(),
            ))
        }
    }

    fn read_payload(&mut self, index: usize) -> Result<Option<PlistValue>, ReadError> {
        let pos = self.object_offset(index)?;
        let marker = *self
            .bytes
            .get(pos)
            .ok_or(ReadError::Malformed("truncated payload"))?;
        let kind = marker >> 4;
        match kind {
            0x04 => {
                let (len, data_start) = self.read_length(marker & 0x0f, pos + 1)?;
                if len > MAX_PLIST_PAYLOAD_BYTES {
                    return Err(ReadError::LimitExceeded {
                        resource: "plist data",
                        limit: MAX_PLIST_PAYLOAD_BYTES,
                    });
                }
                let data_end = data_start
                    .checked_add(len)
                    .filter(|&e| e <= self.offset_table_start)
                    .ok_or(ReadError::Malformed("truncated data payload"))?;
                self.charge_decoded(len)?;
                Ok(Some(PlistValue::Data(
                    self.bytes[data_start..data_end].to_vec(),
                )))
            }
            0x05..=0x07 => {
                let (count, _) = self.read_length(marker & 0x0f, pos + 1)?;
                let byte_len = if kind == 0x06 {
                    count
                        .checked_mul(2)
                        .ok_or(ReadError::Malformed("UTF-16 string overflow"))?
                } else {
                    count
                };
                if byte_len > MAX_PLIST_PAYLOAD_BYTES {
                    return Err(ReadError::LimitExceeded {
                        resource: "plist string",
                        limit: MAX_PLIST_PAYLOAD_BYTES,
                    });
                }
                self.charge_decoded(byte_len)?;
                Ok(self
                    .read_string_with_limit(index, MAX_PLIST_PAYLOAD_BYTES, "plist string")?
                    .map(PlistValue::Text))
            }
            _ => Ok(None),
        }
    }

    fn is_dict(&self, index: usize) -> Result<bool, ReadError> {
        let pos = self.object_offset(index)?;
        let marker = *self
            .bytes
            .get(pos)
            .ok_or(ReadError::Malformed("truncated object"))?;
        Ok((marker >> 4) == 0x0d)
    }

    fn walk_dict(
        &mut self,
        index: usize,
        depth: usize,
        out: &mut PlistFlavors,
    ) -> Result<(), ReadError> {
        if self.active_dicts.contains(&index) {
            return Err(ReadError::Malformed("cyclic plist dictionary"));
        }
        if self.visited_dicts.contains(&index) {
            return Ok(());
        }
        self.active_dicts.insert(index);
        let result = self.walk_dict_inner(index, depth, out);
        self.active_dicts.remove(&index);
        if result.is_ok() {
            self.visited_dicts.insert(index);
        }
        result
    }

    fn walk_dict_inner(
        &mut self,
        index: usize,
        depth: usize,
        out: &mut PlistFlavors,
    ) -> Result<(), ReadError> {
        if depth > MAX_PLIST_DEPTH {
            return Err(ReadError::LimitExceeded {
                resource: "plist depth",
                limit: MAX_PLIST_DEPTH,
            });
        }
        self.visited += 1;
        if self.visited > MAX_PLIST_OBJECTS {
            return Err(ReadError::LimitExceeded {
                resource: "plist objects",
                limit: MAX_PLIST_OBJECTS,
            });
        }
        let pos = self.object_offset(index)?;
        let marker = *self
            .bytes
            .get(pos)
            .ok_or(ReadError::Malformed("truncated dictionary"))?;
        if (marker >> 4) != 0x0d {
            return Err(ReadError::Malformed("expected dictionary root"));
        }
        let (count, refs_start) = self.read_length(marker & 0x0f, pos + 1)?;
        if count > MAX_PLIST_OBJECTS {
            return Err(ReadError::LimitExceeded {
                resource: "plist dictionary entries",
                limit: MAX_PLIST_OBJECTS,
            });
        }
        let keys_bytes = count
            .checked_mul(self.ref_size)
            .ok_or(ReadError::Malformed("dictionary ref overflow"))?;
        let vals_start = refs_start
            .checked_add(keys_bytes)
            .ok_or(ReadError::Malformed("dictionary ref overflow"))?;
        let _refs_end = vals_start
            .checked_add(keys_bytes)
            .filter(|&e| e <= self.offset_table_start)
            .ok_or(ReadError::Malformed("truncated dictionary entries"))?;
        for entry in 0..count {
            self.visited += 1;
            if self.visited > MAX_PLIST_OBJECTS {
                return Err(ReadError::LimitExceeded {
                    resource: "plist objects",
                    limit: MAX_PLIST_OBJECTS,
                });
            }
            let key_ref = self.read_ref(refs_start + entry * self.ref_size)?;
            let val_ref = self.read_ref(vals_start + entry * self.ref_size)?;
            let Some(key) = self.read_key_string(key_ref)? else {
                continue;
            };
            if key == "UTI-Data" && self.is_dict(val_ref)? {
                self.walk_dict(val_ref, depth + 1, out)?;
                continue;
            }
            if is_text_flavor(&key) {
                if out.entries.contains_key(&key) {
                    continue;
                }
                if let Some(payload) = self.read_payload(val_ref)? {
                    record_flavor(out, &mut self.total_bytes, key, payload)?;
                }
            } else {
                record_ignored_key(out, &key);
            }
        }
        Ok(())
    }
}

pub(super) fn parse_bplist(bytes: &[u8]) -> Result<PlistFlavors, ReadError> {
    let (mut plist, top_object) = Bplist::new(bytes)?;
    let mut out = PlistFlavors::default();
    plist.walk_dict(top_object, 0, &mut out)?;
    Ok(out)
}

fn in_root_or_uti(pending_key: &[Option<String>]) -> bool {
    pending_key.len() == 1
        || (pending_key.len() == 2
            && pending_key.first().and_then(Option::as_deref) == Some("UTI-Data"))
}

fn take_entry_key(pending_key: &mut [Option<String>]) -> Option<String> {
    let at_entry = in_root_or_uti(pending_key);
    pending_key
        .last_mut()
        .and_then(Option::take)
        .filter(|_| at_entry)
}

fn push_xml_text(value_text: &mut String, chunk: &str) -> Result<(), ReadError> {
    if value_text.len().saturating_add(chunk.len()) > MAX_PLIST_PAYLOAD_BYTES * 2 {
        return Err(ReadError::LimitExceeded {
            resource: "plist text",
            limit: MAX_PLIST_PAYLOAD_BYTES * 2,
        });
    }
    value_text.push_str(chunk);
    Ok(())
}

fn consume_ignored_value(pending_key: &mut [Option<String>], out: &mut PlistFlavors) {
    if let Some(key) = take_entry_key(pending_key) {
        record_ignored_key(out, &key);
    }
}

pub(super) fn parse_xml_plist(bytes: &[u8]) -> Result<PlistFlavors, ReadError> {
    let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    let source =
        std::str::from_utf8(bytes).map_err(|_| ReadError::Malformed("invalid UTF-8 XML plist"))?;
    let mut reader = Reader::from_str(source);
    let mut out = PlistFlavors::default();
    let mut total_bytes = 0usize;
    let mut saw_plist = false;
    let mut open_plist = false;
    let mut other_depth = 0usize;
    let mut pending_key: Vec<Option<String>> = Vec::new();
    let mut reading_text = false;
    let mut value_text = String::new();
    let mut events = 0usize;

    loop {
        events += 1;
        if events > MAX_PLIST_OBJECTS * 16 {
            return Err(ReadError::LimitExceeded {
                resource: "plist XML events",
                limit: MAX_PLIST_OBJECTS * 16,
            });
        }
        match reader.read_event() {
            Ok(Event::Start(tag)) => {
                let name = tag.local_name();
                if !saw_plist {
                    if name.as_ref() != "plist" {
                        return Err(ReadError::Malformed("XML plist missing root plist element"));
                    }
                    saw_plist = true;
                    open_plist = true;
                    continue;
                }
                if !open_plist || name.as_ref() == "plist" {
                    return Err(ReadError::Malformed(
                        "unexpected element outside plist root",
                    ));
                }
                match name.as_ref() {
                    "dict" => {
                        pending_key.push(None);
                        if pending_key.len() + other_depth > MAX_PLIST_DEPTH {
                            return Err(ReadError::LimitExceeded {
                                resource: "plist depth",
                                limit: MAX_PLIST_DEPTH,
                            });
                        }
                    }
                    "key" | "string" | "data" if other_depth == 0 => {
                        reading_text = true;
                        value_text.clear();
                    }
                    "array" | "integer" | "real" | "date" => {
                        other_depth += 1;
                        if pending_key.len() + other_depth > MAX_PLIST_DEPTH {
                            return Err(ReadError::LimitExceeded {
                                resource: "plist depth",
                                limit: MAX_PLIST_DEPTH,
                            });
                        }
                    }
                    _ => {}
                }
            }
            Ok(Event::Empty(tag)) => {
                let name = tag.local_name();
                if !saw_plist {
                    if name.as_ref() != "plist" {
                        return Err(ReadError::Malformed("XML plist missing root plist element"));
                    }
                    saw_plist = true;
                    continue;
                }
                if !open_plist || name.as_ref() == "plist" {
                    return Err(ReadError::Malformed(
                        "unexpected element outside plist root",
                    ));
                }
                if other_depth != 0 {
                    continue;
                }
                match name.as_ref() {
                    "key" => {
                        if let Some(slot) = pending_key.last_mut() {
                            *slot = Some(String::new());
                        }
                    }
                    "string" | "data" => {
                        if let Some(key) = take_entry_key(&mut pending_key) {
                            record_flavor(
                                &mut out,
                                &mut total_bytes,
                                key,
                                PlistValue::Text(String::new()),
                            )?;
                        }
                    }
                    "dict" | "array" | "integer" | "real" | "date" | "true" | "false" => {
                        consume_ignored_value(&mut pending_key, &mut out);
                    }
                    _ => {}
                }
            }
            Ok(Event::Text(content)) if reading_text => push_xml_text(&mut value_text, &content)?,
            Ok(Event::CData(content)) if reading_text => push_xml_text(&mut value_text, &content)?,
            Ok(Event::GeneralRef(reference)) if reading_text => {
                let text = reference_text(reference.as_ref())
                    .ok_or(ReadError::Malformed("invalid XML entity"))?;
                push_xml_text(&mut value_text, &text)?;
            }
            Ok(Event::End(tag)) => {
                let name = tag.local_name();
                match name.as_ref() {
                    "dict" => {
                        pending_key.pop();
                        if other_depth == 0 {
                            consume_ignored_value(&mut pending_key, &mut out);
                        }
                    }
                    "array" | "integer" | "real" | "date" => {
                        other_depth = other_depth.saturating_sub(1);
                        if other_depth == 0 {
                            consume_ignored_value(&mut pending_key, &mut out);
                        }
                    }
                    "key" if other_depth == 0 => {
                        let key = std::mem::take(&mut value_text).trim().to_owned();
                        if let Some(slot) = pending_key.last_mut() {
                            *slot = Some(key);
                        }
                        reading_text = false;
                    }
                    "string" if other_depth == 0 => {
                        let text = std::mem::take(&mut value_text);
                        reading_text = false;
                        if let Some(key) = take_entry_key(&mut pending_key) {
                            record_flavor(&mut out, &mut total_bytes, key, PlistValue::Text(text))?;
                        }
                    }
                    "data" if other_depth == 0 => {
                        let raw = std::mem::take(&mut value_text);
                        reading_text = false;
                        if let Some(key) = take_entry_key(&mut pending_key) {
                            if is_text_flavor(&key) {
                                let decoded = decode_base64(raw.as_bytes())?;
                                record_flavor(
                                    &mut out,
                                    &mut total_bytes,
                                    key,
                                    PlistValue::Data(decoded),
                                )?;
                            } else {
                                record_ignored_key(&mut out, &key);
                            }
                        }
                    }
                    "plist" => {
                        open_plist = false;
                    }
                    "true" | "false" if other_depth == 0 => {
                        consume_ignored_value(&mut pending_key, &mut out);
                    }
                    _ => {}
                }
            }
            Ok(Event::Eof) => {
                if !saw_plist
                    || open_plist
                    || !pending_key.is_empty()
                    || other_depth != 0
                    || reading_text
                {
                    return Err(ReadError::Malformed("truncated XML plist"));
                }
                break;
            }
            Err(_) => return Err(ReadError::Malformed("malformed XML plist")),
            _ => {}
        }
    }
    Ok(out)
}

fn decode_base64(input: &[u8]) -> Result<Vec<u8>, ReadError> {
    let mut out = Vec::new();
    let mut buf = [0u8; 4];
    let mut len = 0usize;
    let mut pads = 0usize;
    let mut saw_pad = false;
    for &byte in input {
        if byte.is_ascii_whitespace() {
            continue;
        }
        let val = match byte {
            b'A'..=b'Z' if !saw_pad => byte - b'A',
            b'a'..=b'z' if !saw_pad => byte - b'a' + 26,
            b'0'..=b'9' if !saw_pad => byte - b'0' + 52,
            b'+' if !saw_pad => 62,
            b'/' if !saw_pad => 63,
            b'=' if len >= 2 && pads < 2 => {
                saw_pad = true;
                pads += 1;
                0
            }
            _ => return Err(ReadError::Malformed("invalid base64 byte in XML plist")),
        };
        buf[len] = val;
        len += 1;
        if len == 4 {
            if out.len() + (3 - pads) > MAX_PLIST_PAYLOAD_BYTES {
                return Err(ReadError::LimitExceeded {
                    resource: "plist data",
                    limit: MAX_PLIST_PAYLOAD_BYTES,
                });
            }
            out.push((buf[0] << 2) | (buf[1] >> 4));
            if pads < 2 {
                out.push((buf[1] << 4) | (buf[2] >> 2));
            }
            if pads < 1 {
                out.push((buf[2] << 6) | buf[3]);
            }
            len = 0;
            pads = 0;
        }
    }
    if len != 0 {
        return Err(ReadError::Malformed("truncated base64 data in XML plist"));
    }
    Ok(out)
}
