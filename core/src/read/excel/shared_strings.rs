//! Excel shared-string indexing and decoding.

use std::borrow::Cow;
use std::collections::HashMap;
use std::fs::File;
use std::io::{self, BufReader, Read, Seek, SeekFrom};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, PoisonError};

use quick_xml::escape;
use quick_xml::events::{BytesStart, Event};
use quick_xml::Reader;

use super::super::guard::human_bytes;
use super::damaged::xml_error;
use super::element_depth::ElementDepth;
use super::styles::attr_value;
use super::superscript::Raised;
use crate::{Detail, IqlebError};

const MAX_SHARED_STRING_CACHE_BYTES: usize = 1024 * 1024;

const CACHE_ENTRY_OVERHEAD_BYTES: usize = 96;

const SHARED_STRING_BUFFER_BYTES: usize = 8 * 1024;

const READ_BEFORE: u64 = 1 << 63;

fn cache_entry_bytes(text: &str) -> usize {
    CACHE_ENTRY_OVERHEAD_BYTES + text.len()
}

struct ResolvedCache {
    budget: usize,
    bytes: usize,
    resolved: HashMap<u32, String>,
}

impl ResolvedCache {
    fn new(budget: usize) -> Self {
        ResolvedCache {
            budget,
            bytes: 0,
            resolved: HashMap::new(),
        }
    }

    fn get(&self, index: u32) -> Option<String> {
        self.resolved.get(&index).cloned()
    }

    fn insert(&mut self, index: u32, text: &str) {
        let wanted = cache_entry_bytes(text);
        if self.bytes + wanted > self.budget {
            return;
        }
        if self.resolved.insert(index, text.to_string()).is_none() {
            self.bytes += wanted;
        }
    }
}

pub(crate) struct SharedStrings {
    file: Option<File>,
    offsets: Vec<AtomicU64>,
    cache: Mutex<ResolvedCache>,
}

struct PositionalFile<'a> {
    file: &'a File,
    position: u64,
}

impl Read for PositionalFile<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let read = crate::shared_archive::read_at(self.file, buf, self.position)?;
        self.position += read as u64;
        #[cfg(test)]
        SPOOL_BYTES_READ.with(|bytes| bytes.set(bytes.get() + read as u64));
        Ok(read)
    }
}

impl Seek for PositionalFile<'_> {
    fn seek(&mut self, target: SeekFrom) -> io::Result<u64> {
        let (base, delta) = match target {
            SeekFrom::Start(offset) => (0, i128::from(offset)),
            SeekFrom::Current(delta) => (self.position, i128::from(delta)),
            SeekFrom::End(delta) => (self.file.metadata()?.len(), i128::from(delta)),
        };
        self.position = u64::try_from(i128::from(base) + delta).map_err(|_| {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                "seek before the start of the file",
            )
        })?;
        Ok(self.position)
    }
}

impl SharedStrings {
    fn cache(&self) -> std::sync::MutexGuard<'_, ResolvedCache> {
        self.cache.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(crate) fn empty() -> Self {
        SharedStrings {
            file: None,
            offsets: Vec::new(),
            cache: Mutex::new(ResolvedCache::new(MAX_SHARED_STRING_CACHE_BYTES)),
        }
    }

    fn mark_read(&self, index: u32) -> bool {
        self.offsets
            .get(index as usize)
            .is_some_and(|entry| entry.fetch_or(READ_BEFORE, Ordering::Relaxed) & READ_BEFORE != 0)
    }

    pub(super) fn entries(&self) -> u64 {
        self.offsets.len() as u64
    }

    pub(super) fn reader<'a>(
        &'a self,
        resolved_bytes: &'a AtomicU64,
        text_ceiling: u64,
        file_len: u64,
    ) -> SharedStringReader<'a> {
        SharedStringReader {
            table: self,
            source: None,
            resolved_bytes,
            text_ceiling,
            file_len,
        }
    }
}

pub(super) struct SharedStringReader<'a> {
    table: &'a SharedStrings,
    source: Option<BufReader<PositionalFile<'a>>>,
    resolved_bytes: &'a AtomicU64,
    text_ceiling: u64,
    file_len: u64,
}

impl SharedStringReader<'_> {
    pub(super) fn resolve(&mut self, index: u32) -> Result<String, IqlebError> {
        let cached = self.table.cache().get(index);
        let (text, scanned) = match cached {
            Some(text) => (text, 0),
            None => {
                let (text, scanned) = self.read_entry(index)?;
                self.table.cache().insert(index, &text);
                let read_before = self.table.mark_read(index);
                (text, if read_before { scanned } else { 0 })
            }
        };
        let charge = (text.len() as u64).max(scanned);
        #[allow(deprecated)]
        let total = self
            .resolved_bytes
            .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |bytes| {
                Some(bytes.saturating_add(charge))
            })
            .map_or(u64::MAX, |before| before.saturating_add(charge));
        if total > self.text_ceiling {
            return Err(IqlebError::DecompressionBomb {
                path: String::new(),
                expanded: format!(
                    "more than {} of cell text copied from repeated shared strings, {} times the size of this {} file",
                    human_bytes(self.text_ceiling),
                    total / self.file_len.max(1),
                    human_bytes(self.file_len)
                ),
                limit: human_bytes(self.text_ceiling),
            });
        }
        Ok(text)
    }

    fn read_entry(&mut self, index: u32) -> Result<(String, u64), IqlebError> {
        let failed = |detail| IqlebError::ReadFailed {
            path: String::new(),
            detail,
        };
        let table = self.table;
        let entry = table.offsets.get(index as usize).ok_or_else(|| {
            failed(Detail::workbook_damaged(format!(
                "shared string index {index} is out of range (table has {} entries)",
                table.offsets.len()
            )))
        })?;
        let offset = entry.load(Ordering::Relaxed) & !READ_BEFORE;
        let file = table.file.as_ref().ok_or_else(|| {
            failed(Detail::workbook_damaged(
                "shared strings table has offsets but no backing file",
            ))
        })?;
        let source = self.source.get_or_insert_with(|| {
            BufReader::with_capacity(
                SHARED_STRING_BUFFER_BYTES,
                PositionalFile { file, position: 0 },
            )
        });
        source
            .seek(SeekFrom::Start(offset))
            .map_err(|e| failed(Detail::foreign(e)))?;
        let mut reader = Reader::from_reader(source);
        let mut buf = Vec::new();
        let event = reader
            .read_event_into(&mut buf)
            .map_err(|e| failed(Detail::foreign(e)))?;
        match event {
            Event::Empty(_) => Ok((String::new(), reader.buffer_position())),
            Event::Start(_) => {
                let text = concat_runs(&mut reader, &mut buf, usize::MAX).map_err(|e| match e {
                    RunsError::Xml(e) => failed(Detail::foreign(e)),
                    RunsError::TooDeep(depth) => failed(Detail::workbook_damaged(format!(
                        "shared string nests {depth} elements deep"
                    ))),
                })?;
                Ok((text, reader.buffer_position()))
            }
            _ => Err(failed(Detail::workbook_damaged(format!(
                "shared string index {index} does not point at an <si> element"
            )))),
        }
    }
}

#[cfg(test)]
thread_local! {
    pub(crate) static SPOOL_BYTES_READ: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
pub(crate) static UNCOUNTED: AtomicU64 = AtomicU64::new(0);

#[cfg(test)]
struct SharedStringResources {
    index_bytes: usize,
    spool_bytes: u64,
    cache_bytes: usize,
}

#[cfg(test)]
impl SharedStrings {
    fn resolve(&self, index: u32) -> Result<String, IqlebError> {
        self.reader(&UNCOUNTED, u64::MAX, 0).resolve(index)
    }

    fn resources(&self) -> SharedStringResources {
        SharedStringResources {
            index_bytes: self.offsets.len() * std::mem::size_of::<u64>(),
            spool_bytes: self
                .file
                .as_ref()
                .and_then(|file| file.metadata().ok())
                .map_or(0, |metadata| metadata.len()),
            cache_bytes: self.cache().bytes,
        }
    }
}

#[cfg(test)]
impl SharedStringReader<'_> {
    fn buffer_bytes(&self) -> usize {
        self.source.as_ref().map_or(0, BufReader::capacity)
    }
}

fn truncated_error() -> IqlebError {
    IqlebError::ReadFailed {
        path: String::new(),
        detail: Detail::workbook_damaged("truncated shared strings XML"),
    }
}

const MAX_SHARED_STRING_INDEX_BYTES: u64 = 32 * 1024 * 1024;

const MAX_SHARED_STRING_ENTRY_BYTES: u64 = 16 * 1024 * 1024;

fn max_shared_string_entries(index_budget: u64) -> u64 {
    index_budget / std::mem::size_of::<u64>() as u64
}

fn too_many_entries_error(index_budget: u64) -> IqlebError {
    IqlebError::ReadFailed {
        path: String::new(),
        detail: Detail::workbook_over_limit(format!(
            "xl/sharedStrings.xml declares more than {} entries, whose offset index exceeds the limit of {index_budget} bytes",
            max_shared_string_entries(index_budget)
        )),
    }
}

fn entry_too_large_error(index: usize, entry_budget: u64) -> IqlebError {
    IqlebError::ReadFailed {
        path: String::new(),
        detail: Detail::workbook_over_limit(format!(
            "shared string entry {index} exceeds the limit of {entry_budget} bytes"
        )),
    }
}

pub(super) fn from_temp_file(temp: File) -> Result<SharedStrings, IqlebError> {
    from_temp_file_bounded(
        temp,
        MAX_SHARED_STRING_INDEX_BYTES,
        MAX_SHARED_STRING_ENTRY_BYTES,
        MAX_SHARED_STRING_CACHE_BYTES,
    )
}

fn from_temp_file_bounded(
    mut temp: File,
    index_budget: u64,
    entry_budget: u64,
    cache_budget: usize,
) -> Result<SharedStrings, IqlebError> {
    temp.seek(SeekFrom::Start(0))
        .map_err(|e| IqlebError::ReadFailed {
            path: String::new(),
            detail: Detail::foreign(e),
        })?;
    let offsets = index_si_offsets(&temp, index_budget, entry_budget)?;
    Ok(SharedStrings {
        file: Some(temp),
        offsets,
        cache: Mutex::new(ResolvedCache::new(cache_budget)),
    })
}

fn index_si_offsets(
    xml: &File,
    index_budget: u64,
    entry_budget: u64,
) -> Result<Vec<AtomicU64>, IqlebError> {
    let entry_limit = max_shared_string_entries(index_budget);
    let mut reader = Reader::from_reader(BufReader::new(xml));
    let mut buf = Vec::new();
    let mut offsets: Vec<AtomicU64> = Vec::new();
    let mut saw_sst = false;
    let mut closed_sst = false;
    let mut open_si: Option<u64> = None;
    let mut depth = ElementDepth::new("xl/sharedStrings.xml");

    loop {
        let start = reader.buffer_position();
        buf.clear();
        let event = reader.read_event_into(&mut buf).map_err(xml_error)?;
        match &event {
            Event::Start(e) | Event::Empty(e) => {
                let empty = matches!(event, Event::Empty(_));
                if !empty {
                    depth.open()?;
                }
                if e.local_name().as_ref() == "sst" {
                    saw_sst = true;
                    closed_sst |= empty;
                } else if e.local_name().as_ref() == "si" {
                    if offsets.len() as u64 >= entry_limit {
                        return Err(too_many_entries_error(index_budget));
                    }
                    if !empty {
                        open_si = Some(start);
                    }
                    offsets.push(AtomicU64::new(start));
                }
            }
            Event::End(e) => {
                depth.close();
                if e.local_name().as_ref() == "sst" {
                    closed_sst = true;
                } else if e.local_name().as_ref() == "si" {
                    if let Some(opened) = open_si.take() {
                        if reader.buffer_position().saturating_sub(opened) > entry_budget {
                            return Err(entry_too_large_error(offsets.len() - 1, entry_budget));
                        }
                    }
                }
            }
            Event::Eof => {
                if !saw_sst || !closed_sst || open_si.is_some() {
                    return Err(truncated_error());
                }
                break;
            }
            _ => {}
        }
    }
    Ok(offsets)
}

pub(super) enum RunsError {
    Xml(quick_xml::Error),
    TooDeep(usize),
}

impl From<quick_xml::Error> for RunsError {
    fn from(error: quick_xml::Error) -> Self {
        RunsError::Xml(error)
    }
}

pub(super) fn concat_runs<R: std::io::BufRead>(
    reader: &mut Reader<R>,
    buf: &mut Vec<u8>,
    allowance: usize,
) -> Result<String, RunsError> {
    let mut text = String::new();
    let mut run = String::new();
    let mut depth: u32 = 0;
    let mut in_t = false;
    let mut in_rph = false;
    let mut raised = Raised::default();
    loop {
        buf.clear();
        match reader.read_event_into(buf)? {
            Event::Empty(e) if e.local_name().as_ref() == "vertAlign" => {
                raised.set(is_superscript(&e), text.len());
            }
            Event::Start(e) => {
                if e.local_name().as_ref() == "vertAlign" {
                    raised.set(is_superscript(&e), text.len());
                } else if e.local_name().as_ref() == "rPh" {
                    in_rph = true;
                } else if e.local_name().as_ref() == "t" && !in_rph {
                    in_t = true;
                }
                depth += 1;
                if depth as usize > allowance {
                    return Err(RunsError::TooDeep(depth as usize));
                }
            }
            Event::Text(t) if in_t => {
                run.push_str(&t.xml10_content());
            }
            Event::CData(t) if in_t => {
                run.push_str(&t.xml10_content());
            }
            Event::GeneralRef(r) if in_t => {
                run.push(resolve_general_ref(&r)?);
            }
            Event::End(e) => {
                if depth == 0 {
                    break;
                }
                depth -= 1;
                if e.local_name().as_ref() == "t" {
                    in_t = false;
                    text.push_str(&unescape_excel_control_chars(&run));
                    run.clear();
                } else if e.local_name().as_ref() == "rPh" {
                    in_rph = false;
                } else if e.local_name().as_ref() == "r" {
                    raised.set(false, text.len());
                }
            }
            Event::Eof => break,
            _ => {}
        }
    }
    Ok(raised.apply(text))
}

fn is_superscript(tag: &BytesStart) -> bool {
    attr_value(tag, "val").as_deref() == Some("superscript")
}

pub(super) fn resolve_general_ref(
    r: &quick_xml::events::BytesRef,
) -> Result<char, quick_xml::Error> {
    if r.is_char_ref() {
        return r
            .resolve_char_ref()?
            .ok_or_else(|| escape::EscapeError::UnterminatedEntity(0..0).into());
    }
    let name: &str = r;
    escape::resolve_predefined_entity(name)
        .and_then(|s| s.chars().next())
        .ok_or_else(|| escape::EscapeError::UnrecognizedEntity(0..0, name.to_owned()).into())
}

fn escape_unit(bytes: &[u8], i: usize) -> Option<u32> {
    let escape = bytes.get(i..i + 7)?;
    if escape[..2] != *b"_x" || escape[6] != b'_' || !escape[2..6].iter().all(u8::is_ascii_hexdigit)
    {
        return None;
    }
    u32::from_str_radix(std::str::from_utf8(&escape[2..6]).ok()?, 16).ok()
}

fn decode_escape(bytes: &[u8], i: usize) -> Option<(char, usize)> {
    let unit = escape_unit(bytes, i)?;
    if (0xD800..0xDC00).contains(&unit) {
        let low = escape_unit(bytes, i + 7).filter(|low| (0xDC00..0xE000).contains(low))?;
        let ch = char::from_u32(0x10000 + ((unit - 0xD800) << 10) + (low - 0xDC00))?;
        return Some((ch, 14));
    }
    char::from_u32(unit).map(|ch| (ch, 7))
}

const MAX_UNESCAPE_PREALLOC: usize = 64 * 1024;

pub(in crate::read) fn unescape_excel_control_chars(text: &str) -> Cow<'_, str> {
    if !text.contains("_x") {
        return Cow::Borrowed(text);
    }
    let bytes = text.as_bytes();
    let mut out = String::with_capacity(text.len().min(MAX_UNESCAPE_PREALLOC));
    let mut i = 0;
    let mut changed = false;
    while i < bytes.len() {
        if let Some((ch, len)) = decode_escape(bytes, i) {
            out.push(ch);
            i += len;
            changed = true;
            continue;
        }
        let Some(ch) = text[i..].chars().next() else {
            break;
        };
        out.push(ch);
        i += ch.len_utf8();
    }
    if changed {
        Cow::Owned(out)
    } else {
        Cow::Borrowed(text)
    }
}

#[cfg(test)]
mod charge_tests;

#[cfg(test)]
mod held_bytes_tests;

#[cfg(test)]
mod scaling_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn indexed(xml: &str) -> SharedStrings {
        let mut temp = tempfile::tempfile().unwrap();
        temp.write_all(xml.as_bytes()).unwrap();
        from_temp_file(temp).unwrap()
    }

    #[test]
    fn control_char_escapes_decode() {
        let cases = [
            ("_", "_"),
            ("_x", "_x"),
            ("_x0", "_x0"),
            ("_x00", "_x00"),
            ("_x005F_", "_"),
            ("a_xFFFF_b", "a\u{FFFF}b"),
            ("c_xfffe_d", "c\u{FFFE}d"),
            ("_xD800_", "_xD800_"),
            ("_x000D_", "\r"),
            ("_x000", "_x000"),
            ("_x001F_", "\x1F"),
            ("_x000D", "_x000D"),
            ("_x00ZZ_", "_x00ZZ_"),
            ("_x_x_x", "_x_x_x"),
            ("_x000G_", "_x000G_"),
            ("😀_x000D_😀", "😀\r😀"),
            ("_x005F_x0000_", "_x0000_"),
            ("_x005F_x000a_", "_x000a_"),
            ("__x005F_x0000__", "__x0000__"),
            ("Hello_x000D_World", "Hello\rWorld"),
            ("Control_x001F_Char", "Control\x1FChar"),
            ("Hello_x000D_World_x000D_", "Hello\rWorld\r"),
            ("Just_a_normal_string", "Just_a_normal_string"),
            ("Multiple_x000D__x000D__x000D_Chars", "Multiple\r\r\rChars"),
        ];
        for (input, expected) in cases {
            assert_eq!(
                unescape_excel_control_chars(input),
                expected,
                "input {input:?}"
            );
        }
    }

    #[test]
    fn a_written_control_character_round_trips_through_a_shared_string() {
        let table = indexed(r#"<sst><si><t>a_x0000_b</t></si></sst>"#);
        assert_eq!(table.resolve(0).unwrap(), "a\0b");
    }

    #[test]
    fn an_empty_si_resolves_to_an_empty_string() {
        let table = indexed(r#"<sst><si/><si><t>x</t></si></sst>"#);
        assert_eq!(table.resolve(0).unwrap(), "");
        assert_eq!(table.resolve(1).unwrap(), "x");
    }

    #[test]
    fn rich_text_runs_concatenate() {
        let table = indexed(
            r#"<sst><si><r><rPr><b/></rPr><t>Bold</t></r><r><t> and plain</t></r></si></sst>"#,
        );
        assert_eq!(table.resolve(0).unwrap(), "Bold and plain");
    }

    #[test]
    fn phonetic_guide_text_is_excluded_from_the_resolved_string() {
        let table = indexed(
            r#"<sst><si><t>漢字</t><rPh sb="0" eb="2"><t>かんじ</t></rPh><phoneticPr fontId="1"/></si></sst>"#,
        );
        assert_eq!(table.resolve(0).unwrap(), "漢字");
    }

    #[test]
    fn phonetic_guide_text_on_a_rich_text_run_is_still_excluded() {
        let table = indexed(
            r#"<sst><si><r><t>漢字</t></r><rPh sb="0" eb="2"><t>かんじ</t></rPh><phoneticPr fontId="1"/></si></sst>"#,
        );
        assert_eq!(table.resolve(0).unwrap(), "漢字");
    }

    #[test]
    fn a_namespace_prefixed_table_resolves_like_an_unprefixed_one() {
        let table = indexed(
            r#"<x:sst xmlns:x="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><x:si><x:t>Amina</x:t></x:si><x:si><x:r><x:rPr><x:b/></x:rPr><x:t>Bold</x:t></x:r><x:r><x:t> and plain</x:t></x:r></x:si><x:si><x:t>漢字</x:t><x:rPh sb="0" eb="2"><x:t>かんじ</x:t></x:rPh></x:si><x:si/></x:sst>"#,
        );
        assert_eq!(table.resolve(0).unwrap(), "Amina");
        assert_eq!(table.resolve(1).unwrap(), "Bold and plain");
        assert_eq!(table.resolve(2).unwrap(), "漢字");
        assert_eq!(table.resolve(3).unwrap(), "");
    }

    #[test]
    fn entities_and_numeric_character_references_decode() {
        let table = indexed(
            r#"<sst><si><t>Tom &amp; Jerry</t></si><si><t>&lt;tag&gt;</t></si><si><t>&#32;&#32;</t></si></sst>"#,
        );
        assert_eq!(table.resolve(0).unwrap(), "Tom & Jerry");
        assert_eq!(table.resolve(1).unwrap(), "<tag>");
        assert_eq!(table.resolve(2).unwrap(), "  ");
    }

    #[test]
    fn xml_space_preserve_does_not_get_trimmed() {
        let table = indexed(r#"<sst><si><t xml:space="preserve">  padded  </t></si></sst>"#);
        assert_eq!(table.resolve(0).unwrap(), "  padded  ");
    }

    #[test]
    fn an_out_of_range_index_is_an_error_not_a_blank() {
        let table = indexed(r#"<sst><si><t>only one</t></si></sst>"#);
        assert!(table.resolve(1).is_err());
        assert!(table.resolve(999).is_err());
    }

    #[test]
    fn unparseable_or_truncated_shared_strings_errors() {
        let mut temp_invalid = tempfile::tempfile().unwrap();
        temp_invalid.write_all(b"not xml at all").unwrap();
        assert!(from_temp_file(temp_invalid).is_err());

        let mut temp_corrupt = tempfile::tempfile().unwrap();
        temp_corrupt.write_all(b"<sst><si><t>broken").unwrap();
        assert!(from_temp_file(temp_corrupt).is_err());

        let mut temp_unclosed = tempfile::tempfile().unwrap();
        temp_unclosed
            .write_all(b"<sst><si><t>unclosed sst</t></si>")
            .unwrap();
        assert!(from_temp_file(temp_unclosed).is_err());

        let temp_empty = tempfile::tempfile().unwrap();
        assert!(from_temp_file(temp_empty).is_err());
    }

    #[test]
    fn a_shared_string_table_past_the_index_budget_is_refused() {
        let entries = max_shared_string_entries(MAX_SHARED_STRING_INDEX_BYTES) as usize + 1;
        let mut xml = String::with_capacity(entries * 5 + 16);
        xml.push_str("<sst>");
        for _ in 0..entries {
            xml.push_str("<si/>");
        }
        xml.push_str("</sst>");
        let mut temp = tempfile::tempfile().unwrap();
        temp.write_all(xml.as_bytes()).unwrap();
        assert!(
            from_temp_file(temp).is_err(),
            "an index larger than its byte budget must be refused"
        );
    }

    #[test]
    fn a_single_shared_string_entry_past_the_entry_budget_is_refused() {
        let text = "a".repeat(MAX_SHARED_STRING_ENTRY_BYTES as usize + 1);
        let mut temp = tempfile::tempfile().unwrap();
        write!(temp, "<sst><si><t>{text}</t></si></sst>").unwrap();
        assert!(
            from_temp_file(temp).is_err(),
            "a single entry larger than its byte budget must be refused"
        );
    }

    fn bounded(
        xml: &str,
        index_budget: u64,
        entry_budget: u64,
    ) -> Result<SharedStrings, IqlebError> {
        cache_bounded(
            xml,
            index_budget,
            entry_budget,
            MAX_SHARED_STRING_CACHE_BYTES,
        )
    }

    fn cache_bounded(
        xml: &str,
        index_budget: u64,
        entry_budget: u64,
        cache_budget: usize,
    ) -> Result<SharedStrings, IqlebError> {
        let mut temp = tempfile::tempfile().unwrap();
        temp.write_all(xml.as_bytes()).unwrap();
        from_temp_file_bounded(temp, index_budget, entry_budget, cache_budget)
    }

    fn table_of(entries: usize) -> String {
        let mut xml = String::from("<sst>");
        for index in 0..entries {
            xml.push_str(&format!("<si><t>{index}</t></si>"));
        }
        xml.push_str("</sst>");
        xml
    }

    #[test]
    fn an_index_at_or_below_its_budget_is_accepted_and_one_entry_past_it_is_refused() {
        let index_budget = 4 * std::mem::size_of::<u64>() as u64;

        let below = bounded(&table_of(3), index_budget, MAX_SHARED_STRING_ENTRY_BYTES)
            .expect("fewer entries than the budget allows");
        assert_eq!(below.resolve(2).unwrap(), "2");

        let at = bounded(&table_of(4), index_budget, MAX_SHARED_STRING_ENTRY_BYTES)
            .expect("exactly as many entries as the budget allows");
        assert_eq!(at.resolve(3).unwrap(), "3");

        assert!(
            bounded(&table_of(5), index_budget, MAX_SHARED_STRING_ENTRY_BYTES).is_err(),
            "one entry past the index budget must be refused"
        );
    }

    #[test]
    fn an_entry_at_or_below_its_budget_is_accepted_and_one_byte_past_it_is_refused() {
        let text = "a".repeat(64);
        let xml = format!("<sst><si><t>{text}</t></si></sst>");
        let entry_bytes = ("<si><t>".len() + text.len() + "</t></si>".len()) as u64;

        let below = bounded(&xml, MAX_SHARED_STRING_INDEX_BYTES, entry_bytes + 32)
            .expect("an entry below its budget resolves");
        assert_eq!(below.resolve(0).unwrap(), text);

        let at = bounded(&xml, MAX_SHARED_STRING_INDEX_BYTES, entry_bytes)
            .expect("an entry exactly at its budget resolves");
        assert_eq!(at.resolve(0).unwrap(), text);

        assert!(
            bounded(&xml, MAX_SHARED_STRING_INDEX_BYTES, entry_bytes - 1).is_err(),
            "one byte past the entry budget must be refused"
        );
    }

    #[test]
    fn a_refused_table_names_the_limit_it_exceeded() {
        let index_budget = 2 * std::mem::size_of::<u64>() as u64;
        let Err(too_many) = bounded(&table_of(3), index_budget, MAX_SHARED_STRING_ENTRY_BYTES)
        else {
            panic!("three entries do not fit a two-entry index");
        };
        assert!(
            too_many
                .to_string()
                .contains(&format!("{index_budget} bytes")),
            "the refusal must name the index limit and its units: {too_many}"
        );

        let Err(too_big) = bounded(
            "<sst><si><t>abcdefghij</t></si></sst>",
            MAX_SHARED_STRING_INDEX_BYTES,
            8,
        ) else {
            panic!("one entry does not fit an eight-byte entry budget");
        };
        assert!(
            too_big.to_string().contains("8 bytes"),
            "the refusal must name the entry limit and its units: {too_big}"
        );
    }

    fn cached(xml: &str, cache_budget: usize) -> SharedStrings {
        cache_bounded(
            xml,
            MAX_SHARED_STRING_INDEX_BYTES,
            MAX_SHARED_STRING_ENTRY_BYTES,
            cache_budget,
        )
        .expect("a well-formed table indexes")
    }

    #[test]
    fn a_repeated_index_resolves_to_the_same_text_as_its_first_read() {
        let table =
            indexed(r#"<sst><si><t>Amina</t></si><si><t>Omar</t></si><si><t>Zara</t></si></sst>"#);
        for pass in 0..4 {
            for (index, expected) in ["Amina", "Omar", "Zara"].iter().enumerate() {
                assert_eq!(
                    &table.resolve(index as u32).unwrap(),
                    expected,
                    "pass {pass} changed what index {index} resolves to"
                );
            }
        }
    }

    #[test]
    fn a_cache_too_small_for_the_table_still_resolves_every_entry() {
        let entries = 64;
        let budget = 4 * (CACHE_ENTRY_OVERHEAD_BYTES + 2);
        let table = cached(&table_of(entries), budget);
        for pass in 0..3 {
            for index in 0..entries {
                assert_eq!(
                    table.resolve(index as u32).unwrap(),
                    index.to_string(),
                    "pass {pass} lost entry {index}"
                );
                assert!(
                    table.resources().cache_bytes <= budget,
                    "the cache grew past {budget} bytes at entry {index}"
                );
            }
        }
        assert!(table.resources().cache_bytes > 0);
    }

    #[test]
    fn a_full_cache_stops_admitting_rather_than_evicting_what_it_holds() {
        let entries = 64;
        let admits = 4;
        let table = cached(
            &table_of(entries),
            admits * (CACHE_ENTRY_OVERHEAD_BYTES + 1),
        );
        for index in 0..entries {
            table.resolve(index as u32).unwrap();
        }
        let full = table.resources().cache_bytes;
        assert_eq!(full, admits * (CACHE_ENTRY_OVERHEAD_BYTES + 1));

        for index in (0..entries).rev() {
            table.resolve(index as u32).unwrap();
        }
        assert_eq!(
            table.resources().cache_bytes,
            full,
            "a full cache must neither grow nor churn"
        );
    }

    #[test]
    fn an_entry_larger_than_the_whole_cache_budget_is_never_admitted() {
        let text = "a".repeat(512);
        let xml = format!("<sst><si><t>{text}</t></si></sst>");
        let table = cached(&xml, CACHE_ENTRY_OVERHEAD_BYTES + 16);
        assert_eq!(table.resolve(0).unwrap(), text);
        assert_eq!(table.resolve(0).unwrap(), text);
        assert_eq!(table.resources().cache_bytes, 0);
    }

    fn resolve_in_turn(table: &SharedStrings, indices: &[u32]) -> Vec<Result<String, String>> {
        let mut strings = table.reader(&UNCOUNTED, u64::MAX, 0);
        indices
            .iter()
            .map(|&index| strings.resolve(index).map_err(|error| error.to_string()))
            .collect()
    }

    #[test]
    fn a_zero_byte_cache_budget_resolves_without_caching() {
        let entries = 8;
        let table = cached(&table_of(entries), 0);
        let indices: Vec<u32> = (0..entries as u32).collect();
        for (index, text) in resolve_in_turn(&table, &indices).into_iter().enumerate() {
            assert_eq!(text.unwrap(), index.to_string());
        }
        assert_eq!(table.resources().cache_bytes, 0);
    }

    #[test]
    fn every_entry_resolves_the_same_whatever_order_it_is_read_in() {
        let head = "a".repeat(6_000);
        let tail = "b".repeat(6_000);
        let xml = format!(
            "<sst><si><t>Amina</t></si><si><r><t>{head}</t></r><r><t>&amp;{tail}</t></r></si><si><t>Omar</t></si><si/><si><t>Zara</t></si></sst>"
        );
        let expected = [
            "Amina".to_string(),
            format!("{head}&{tail}"),
            "Omar".to_string(),
            String::new(),
            "Zara".to_string(),
        ];
        let order = [0, 1, 2, 3, 4, 4, 3, 2, 1, 0, 2, 2, 0, 4, 1, 3, 1, 1, 2];
        let table = cached(&xml, 0);
        for (&index, text) in order.iter().zip(resolve_in_turn(&table, &order)) {
            assert!(
                text.as_deref() == Ok(expected[index as usize].as_str()),
                "index {index} resolved to {} bytes, not the {} it holds",
                text.map_or(0, |text| text.len()),
                expected[index as usize].len()
            );
        }
    }

    #[test]
    fn a_resolution_that_fails_partway_leaves_the_next_one_whole() {
        let long = "a".repeat(12_000);
        let xml = format!(
            "<sst><si><t>first</t></si><si><t>{long}&bogus;</t></si><si><t>next</t></si><si><t>&bogus;</t></si><si><t>{long}</t></si></sst>"
        );
        let table = cached(&xml, 0);
        let order = [0, 1, 2, 1, 3, 4, 3, 0, 9, 2, 1, 4, 0];
        let resolved = resolve_in_turn(&table, &order);
        for (&index, text) in order.iter().zip(&resolved) {
            match index {
                0 => assert_eq!(text.as_deref(), Ok("first")),
                2 => assert_eq!(text.as_deref(), Ok("next")),
                4 => assert!(
                    text.as_deref() == Ok(long.as_str()),
                    "index 4 lost its text"
                ),
                _ => assert!(text.is_err(), "index {index} must stay an error"),
            }
        }
    }

    #[test]
    fn the_index_the_spool_and_the_cache_are_accounted_separately() {
        let entries = 32;
        let table = cached(&table_of(entries), MAX_SHARED_STRING_CACHE_BYTES);
        let cold = table.resources();
        assert_eq!(cold.index_bytes, entries * std::mem::size_of::<u64>());
        assert_eq!(cold.cache_bytes, 0);
        assert!(cold.spool_bytes > 0);

        for index in 0..entries {
            table.resolve(index as u32).unwrap();
        }
        let warm = table.resources();
        assert_eq!(warm.index_bytes, cold.index_bytes);
        assert_eq!(warm.spool_bytes, cold.spool_bytes);
        assert!(warm.cache_bytes >= entries * CACHE_ENTRY_OVERHEAD_BYTES);
        assert!(warm.cache_bytes <= MAX_SHARED_STRING_CACHE_BYTES);
    }

    #[test]
    fn the_read_buffer_is_accounted_apart_from_the_index_the_spool_and_the_cache() {
        let entries = 32;
        let table = cached(&table_of(entries), MAX_SHARED_STRING_CACHE_BYTES);
        let cold = table.resources();
        let mut first_pass = table.reader(&UNCOUNTED, u64::MAX, 0);
        assert_eq!(first_pass.buffer_bytes(), 0);
        for index in 0..entries {
            first_pass.resolve(index as u32).unwrap();
            assert_eq!(first_pass.buffer_bytes(), SHARED_STRING_BUFFER_BYTES);
        }
        let warm = table.resources();
        assert_eq!(warm.index_bytes, cold.index_bytes);
        assert_eq!(warm.spool_bytes, cold.spool_bytes);
        assert_eq!(
            warm.cache_bytes,
            (0..entries)
                .map(|index| cache_entry_bytes(&index.to_string()))
                .sum::<usize>()
        );

        let mut second_pass = table.reader(&UNCOUNTED, u64::MAX, 0);
        for index in 0..entries {
            second_pass.resolve(index as u32).unwrap();
        }
        assert_eq!(
            second_pass.buffer_bytes(),
            0,
            "a pass the cache fully serves never allocates a buffer"
        );
    }

    #[test]
    fn an_out_of_range_index_stays_an_error_once_the_cache_is_warm() {
        let table = indexed(r#"<sst><si><t>only one</t></si></sst>"#);
        for _ in 0..3 {
            assert_eq!(table.resolve(0).unwrap(), "only one");
            assert!(table.resolve(1).is_err());
            assert!(SharedStrings::empty().resolve(0).is_err());
        }
    }
}
