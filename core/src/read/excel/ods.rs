use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{self, BufRead, BufReader, Cursor, Read, Seek, Write};
use std::path::Path;

use calamine::{Data, Range};
use quick_xml::events::{BytesStart, Event};
use quick_xml::name::{NamespaceResolver, QName, ResolveResult};
use quick_xml::Reader;

use super::super::dimensions::MAX_EXCEL_ROWS;
use super::ods_stream::{Bounded, Mode, Rewriter, Status, Stop};
use super::shared_strings::resolve_general_ref;
use super::styles::{attr_value, is_exact_whole, MAX_PADDED_DIGITS};
use crate::read::guard::human_bytes;
use crate::read::xml_attributes::first_attributes;
use crate::shared_archive::Archive;
use crate::write::first_failure::FirstFailure;
use crate::{Detail, IqlebError};

const UTF8_BOM: &[u8] = b"\xEF\xBB\xBF";
const MANIFEST_LIMIT: u64 = 8 * 1024 * 1024;
const PART_LIMIT: u64 = 64 * 1024 * 1024;
pub(super) const REWRITE_CEILINGS: u64 = 4;

#[derive(Debug)]
pub(super) enum Refusal {
    Over,
    Growth { input: u64, cap: u64 },
    TwoByteOrderMarks,
    Temp(io::Error),
}

pub(super) fn rewrite_cap(ceiling: u64) -> usize {
    usize::try_from(ceiling.saturating_mul(REWRITE_CEILINGS)).unwrap_or(usize::MAX)
}

pub(super) const ODF_NAMESPACES: [(&str, &str); 5] = [
    ("urn:oasis:names:tc:opendocument:xmlns:office:1.0", "office"),
    ("urn:oasis:names:tc:opendocument:xmlns:table:1.0", "table"),
    ("urn:oasis:names:tc:opendocument:xmlns:text:1.0", "text"),
    ("urn:oasis:names:tc:opendocument:xmlns:style:1.0", "style"),
    ("urn:oasis:names:tc:opendocument:xmlns:drawing:1.0", "draw"),
];

type Correction = (
    std::ops::Range<usize>,
    std::ops::Range<usize>,
    Data,
    Result<Data, String>,
);

type Corrections = Vec<Correction>;

const CORRECTION_GROWTH: usize = 1 << 20;

pub(super) fn is_markup_whitespace(text: &[u8]) -> bool {
    text.iter()
        .all(|byte| matches!(byte, b' ' | b'\t' | b'\r' | b'\n'))
}

pub(super) fn content_is_encrypted(path: &Path) -> bool {
    let Ok(mut archive) = crate::shared_archive::open(path) else {
        return false;
    };
    let Ok(manifest) = archive.by_name("META-INF/manifest.xml") else {
        return false;
    };
    let mut xml = Reader::from_reader(BufReader::new(manifest.take(MANIFEST_LIMIT)));
    let (mut buf, mut in_content) = (Vec::new(), false);
    while let Ok(event) = xml.read_event_into(&mut buf) {
        match event {
            Event::Start(tag) if tag.local_name().as_ref() == "file-entry" => {
                in_content = first_attributes(&tag).any(|attribute| {
                    attribute.key.local_name().as_ref() == "full-path"
                        && attribute.value.as_ref() == "content.xml"
                });
            }
            Event::End(tag) if tag.local_name().as_ref() == "file-entry" => in_content = false,
            Event::Start(tag) | Event::Empty(tag)
                if in_content && tag.local_name().as_ref() == "encryption-data" =>
            {
                return true;
            }
            Event::Eof => break,
            _ => {}
        }
        buf.clear();
    }
    false
}

pub(super) const MAX_BINDINGS_IN_SCOPE: usize = 256;

fn canonical_prefix(uri: &str) -> Option<&'static str> {
    ODF_NAMESPACES
        .iter()
        .find_map(|(known, prefix)| (*known == uri).then_some(*prefix))
}

pub(super) enum Resolved {
    Same,
    Renamed(String),
    Foreign,
}

pub(super) fn resolved_name(
    resolved: ResolveResult,
    name: QName,
    odf: &HashSet<String>,
) -> Resolved {
    let ResolveResult::Bound(namespace) = resolved else {
        return Resolved::Same;
    };
    let prefix = name.prefix().map(|prefix| prefix.into_inner());
    match (canonical_prefix(namespace.into_inner()), prefix) {
        (Some(target), prefix) if prefix != Some(target) => {
            Resolved::Renamed(format!("{target}:{}", name.local_name().into_inner()))
        }
        (None, Some(prefix)) if odf.contains(prefix) => Resolved::Foreign,
        _ => Resolved::Same,
    }
}

pub(super) fn is_foreign(resolver: &NamespaceResolver, name: QName, odf: &HashSet<String>) -> bool {
    matches!(
        resolved_name(resolver.resolve_element(name).0, name, odf),
        Resolved::Foreign
    )
}

pub(super) fn remember_odf_prefixes(tag: &BytesStart, odf: &mut HashSet<String>) -> usize {
    let mut declared = 0;
    for attribute in tag.attributes().with_checks(false).flatten() {
        let key = attribute.key.as_ref();
        if key == "xmlns" || key.starts_with("xmlns:") {
            declared += 1;
        }
        if let Some(prefix) = key.strip_prefix("xmlns:") {
            if canonical_prefix(&attribute.value).is_some() {
                odf.insert(prefix.to_owned());
            }
        }
    }
    declared
}

pub(super) fn renamed_tag(
    resolver: &NamespaceResolver,
    tag: &BytesStart,
    odf: &HashSet<String>,
) -> Option<Vec<u8>> {
    let name = tag.name();
    let mut changed = false;
    let mut bytes = match resolved_name(resolver.resolve_element(name).0, name, odf) {
        Resolved::Renamed(renamed) => {
            changed = true;
            renamed.into_bytes()
        }
        _ => name.as_ref().as_bytes().to_vec(),
    };
    for attribute in tag.attributes().with_checks(false) {
        let attribute = attribute.ok()?;
        let key = attribute.key;
        let resolved = resolved_name(resolver.resolve_attribute(key).0, key, odf);
        let key = match &resolved {
            Resolved::Same => key.as_ref(),
            Resolved::Renamed(renamed) => renamed.as_str(),
            Resolved::Foreign => {
                changed = true;
                continue;
            }
        };
        changed |= matches!(resolved, Resolved::Renamed(_));
        bytes.push(b' ');
        bytes.extend_from_slice(key.as_bytes());
        bytes.extend_from_slice(b"=\"");
        for byte in attribute.value.bytes() {
            if byte == b'"' {
                bytes.extend_from_slice(b"&quot;");
            } else {
                bytes.push(byte);
            }
        }
        bytes.push(b'"');
    }
    changed.then_some(bytes)
}

pub(super) fn written_name<'a>(
    replacement: &'a Option<Vec<u8>>,
    original: &'a str,
    lead: usize,
) -> &'a [u8] {
    match replacement {
        Some(bytes) => {
            let rest = &bytes[lead.min(bytes.len())..];
            let stop = rest
                .iter()
                .position(|byte| matches!(byte, b' ' | b'>' | b'/'))
                .unwrap_or(rest.len());
            &rest[..stop]
        }
        None => original.as_bytes(),
    }
}

pub(super) fn has_no_value(
    resolver: &NamespaceResolver,
    tag: &BytesStart,
    odf: &HashSet<String>,
) -> bool {
    !tag.attributes()
        .with_checks(false)
        .flatten()
        .any(|attribute| {
            let resolved = resolved_name(
                resolver.resolve_attribute(attribute.key).0,
                attribute.key,
                odf,
            );
            let key = match &resolved {
                Resolved::Same => attribute.key.as_ref(),
                Resolved::Renamed(renamed) => renamed.as_str(),
                Resolved::Foreign => return false,
            };
            match key {
                "office:value-type"
                | "office:value"
                | "office:string-value"
                | "office:date-value"
                | "office:time-value"
                | "office:boolean-value" => true,
                "calcext:value-type" => attribute.value.as_ref() == "error",
                _ => false,
            }
        })
}

enum Staging {
    Written(crate::claim::StagedTemp, bool),
    Unchanged,
    Failed,
}

fn open_content<'a>(
    archive: &'a mut Archive,
    limit: u64,
    mode: Mode,
    status: &Status,
) -> Option<(Rewriter<impl Read + 'a>, u64)> {
    let entry = archive.by_name("content.xml").ok()?;
    let declared = entry.size();
    let mut source = Bounded::new(entry, limit, status.clone());
    let (mut head, mut length) = ([0u8; 6], 0);
    while length < head.len() {
        match source.read(&mut head[length..]).ok()? {
            0 => break,
            read => length += read,
        }
    }
    let bom = head[..length].starts_with(UTF8_BOM);
    if bom && head[UTF8_BOM.len()..length].starts_with(UTF8_BOM) {
        return None;
    }
    let skipped = if bom { UTF8_BOM.len() } else { 0 };
    let prefix = head[skipped..length].to_vec();
    let size = declared - skipped as u64;
    let cap = if mode == Mode::StripOnly {
        u64::MAX
    } else {
        rewrite_cap(limit) as u64
    };
    let input = Cursor::new(prefix).chain(source);
    Some((Rewriter::new(input, mode, size, cap, status.clone()), size))
}

fn refusal_of(status: &Status) -> Result<(), Refusal> {
    match super::ods_stream::stopped(status) {
        Some(Stop::Over) => Err(Refusal::Over),
        Some(Stop::Growth { input, cap }) => Err(Refusal::Growth { input, cap }),
        _ => Ok(()),
    }
}

fn stage(archive: &mut Archive, limit: u64, mode: Mode) -> Result<Staging, Refusal> {
    let status = Status::default();
    let Some((mut probe, _)) = open_content(archive, limit, mode, &status) else {
        refusal_of(&status)?;
        return Ok(Staging::Failed);
    };
    if probe.probe().is_err() {
        refusal_of(&status)?;
        return Ok(Staging::Failed);
    }
    if !probe.changed() {
        return Ok(Staging::Unchanged);
    }
    drop(probe);
    let status = Status::default();
    let written = write_staged(archive, limit, mode, &status);
    refusal_of(&status)?;
    Ok(written
        .map_err(Refusal::Temp)?
        .map_or(Staging::Failed, |(file, renamed)| {
            Staging::Written(file, renamed)
        }))
}

fn write_staged(
    archive: &mut Archive,
    limit: u64,
    mode: Mode,
    status: &Status,
) -> io::Result<Option<(crate::claim::StagedTemp, bool)>> {
    let file = crate::claim::staged_temp()?;
    let mut sink = FirstFailure::uncancellable(crate::claim::open_for_write(&file)?);
    let renamed = write_parts(archive, limit, mode, status, &mut sink);
    match sink.take_failure() {
        Some(failure) => Err(failure),
        None => Ok(renamed.map(|renamed| (file, renamed))),
    }
}

fn write_parts(
    archive: &mut Archive,
    limit: u64,
    mode: Mode,
    status: &Status,
    sink: &mut (impl Write + Seek),
) -> Option<bool> {
    let mut zip = zip::ZipWriter::new(sink);
    let stored =
        zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    for name in ["mimetype", "META-INF/manifest.xml"] {
        let mut part = Vec::new();
        if let Ok(entry) = archive.by_name(name) {
            entry.take(PART_LIMIT + 1).read_to_end(&mut part).ok()?;
            if part.len() as u64 > PART_LIMIT {
                return None;
            }
            zip.start_file(name, stored).ok()?;
            zip.write_all(&part).ok()?;
        }
    }
    let (mut rewriter, size) = open_content(archive, limit, mode, status)?;
    let most = if mode == Mode::StripOnly {
        size
    } else {
        (rewrite_cap(limit) as u64).saturating_sub(size)
    };
    zip.start_file(
        "content.xml",
        stored.large_file(needs_zip64(most, ZIP64_ABOVE)),
    )
    .ok()?;
    loop {
        let chunk = rewriter.fill_buf().ok()?;
        if chunk.is_empty() {
            break;
        }
        zip.write_all(chunk).ok()?;
        let length = chunk.len();
        rewriter.consume(length);
    }
    let renamed = rewriter.renamed;
    drop(rewriter);
    zip.finish().ok()?;
    Some(renamed)
}

pub(super) fn staged(
    path: &Path,
    content_limit: u64,
) -> Result<Option<(crate::claim::StagedTemp, bool)>, Refusal> {
    let Ok(mut archive) = crate::shared_archive::open(path) else {
        return Ok(None);
    };
    let mut head = [0; 6];
    match archive.by_name("content.xml") {
        Ok(mut entry) => drop(entry.read_exact(&mut head)),
        Err(_) => return Ok(None),
    }
    if head.starts_with(UTF8_BOM) && head[UTF8_BOM.len()..].starts_with(UTF8_BOM) {
        return Err(Refusal::TwoByteOrderMarks);
    }
    match stage(&mut archive, content_limit, Mode::RenameAndStrip)? {
        Staging::Written(file, renamed) => Ok(Some((file, renamed))),
        Staging::Unchanged => Ok(None),
        Staging::Failed => match stage(&mut archive, content_limit, Mode::StripOnly)? {
            Staging::Written(file, _) => Ok(Some((file, false))),
            _ => Ok(None),
        },
    }
}

const ZIP64_ABOVE: u64 = u32::MAX as u64;

pub(super) fn needs_zip64(bytes: u64, above: u64) -> bool {
    bytes > above
}

pub(super) fn staging_refused(path: &Path, ceiling: u64, refusal: Refusal) -> IqlebError {
    let sentence = match refusal {
        Refusal::Over => format!(
            "content.xml is larger than the {} ODS pre-flight limit, so Iqleb can't safely prepare it for the spreadsheet reader",
            human_bytes(ceiling)
        ),
        Refusal::Growth { input, cap } => format!(
            "preparing content.xml ({}) for the spreadsheet reader would take more than {}, so Iqleb can't safely convert it",
            human_bytes(input),
            human_bytes(cap)
        ),
        Refusal::Temp(cause) => {
            return IqlebError::temp_unusable("the temporary copy of this .ods workbook", cause)
        }
        Refusal::TwoByteOrderMarks => {
            return IqlebError::InvalidData {
                path: path.display().to_string(),
                expected: Detail::name(super::package_name(path)),
                detail: Detail::workbook_damaged("its content.xml starts with two UTF-8 byte-order marks"),
            }
        }
    };
    IqlebError::NeedsMemory {
        path: path.display().to_string(),
        detail: Detail::ods_refused(sentence),
    }
}

pub(super) type SheetCorrections = HashMap<String, Corrections>;

pub(super) fn correct_cells(
    corrections: &SheetCorrections,
    sheet: &str,
    range: &mut Range<Data>,
) -> Result<(), String> {
    let (Some((last_row, last_column)), Some(cells)) = (range.end(), corrections.get(sheet)) else {
        return Ok(());
    };
    for (rows, columns, read, corrected) in cells {
        for row in rows.start..rows.end.min(last_row as usize + 1) {
            for column in columns.start..columns.end.min(last_column as usize + 1) {
                let position = (row as u32, column as u32);
                if range.get_value(position) == Some(read) {
                    range.set_value(position, corrected.clone()?);
                }
            }
        }
    }
    Ok(())
}

pub(super) fn corrections(path: &Path, only: Option<&str>) -> SheetCorrections {
    let mut found = HashMap::new();
    scan(path, only, &mut found);
    found
}

fn scan(path: &Path, only: Option<&str>, found: &mut SheetCorrections) -> Option<()> {
    let mut archive = zip::ZipArchive::new(File::open(path).ok()?).ok()?;
    let mut xml = Reader::from_reader(BufReader::new(archive.by_name("content.xml").ok()?));
    xml.config_mut().expand_empty_elements = true;
    xml.config_mut().check_end_names = false;
    let (mut buf, mut skipped) = (Vec::new(), Vec::new());
    let (mut current, mut row, mut rows, mut column): (Option<(String, Corrections)>, _, _, _) =
        (None, 0, 0, 0usize);
    let (mut style, mut positions) = (None, HashMap::new());
    loop {
        match xml.read_event_into(&mut buf).ok()? {
            Event::Start(tag) if current.is_none() && tag.name() == QName("style:style") => {
                style = attr_value(&tag, "style:name")
                    .filter(|_| attr_value(&tag, "style:family").as_deref() == Some("text"));
            }
            Event::End(tag) if tag.name() == QName("style:style") => style = None,
            Event::Start(tag) if tag.name() == QName("style:text-properties") => {
                if let (Some(name), Some(position)) =
                    (&style, attr_value(&tag, "style:text-position"))
                {
                    positions.insert(name.clone(), super::superscript::is_raised(&position));
                }
            }
            Event::Start(tag) if current.is_none() && tag.name() == QName("table:table") => {
                current = attr_value(&tag, "table:name")
                    .filter(|name| only.is_none_or(|only| only == name))
                    .map(|name| (name, Vec::new()));
                (row, rows, column) = (0, 0, 0);
            }
            Event::End(tag) if tag.name() == QName("table:table") => {
                if let Some((name, cells)) = current.take() {
                    found.entry(name).or_insert(cells);
                    if only.is_some() {
                        return Some(());
                    }
                }
            }
            Event::Start(tag) if current.is_some() && tag.name() == QName("table:table-row") => {
                row += rows;
                rows =
                    repeats(&tag, "table:number-rows-repeated").min(MAX_EXCEL_ROWS as usize - row);
                column = 0;
            }
            Event::Start(tag)
                if current.is_some()
                    && matches!(
                        tag.name().as_ref(),
                        "table:table-cell" | "table:covered-table-cell"
                    ) =>
            {
                let cells = &mut current.as_mut()?.1;
                let columns =
                    column..column.saturating_add(repeats(&tag, "table:number-columns-repeated"));
                column = columns.end;
                if cells.len() == cells.capacity() {
                    cells.reserve_exact((cells.len() / 8 + 16).min(CORRECTION_GROWTH));
                }
                let value_type = attr_value(&tag, "office:value-type");
                let string_value = attr_value(&tag, "office:string-value");
                if value_type.as_deref() == Some("string") && string_value.is_none() {
                    let (read, text) = styled_text(&mut xml, &mut skipped, &positions)?;
                    if read != text {
                        cells.push((
                            row..row + rows,
                            columns,
                            Data::String(read),
                            Ok(Data::String(text)),
                        ));
                    }
                } else if string_value.as_deref() == Some("")
                    && attr_value(&tag, "calcext:value-type").as_deref() == Some("error")
                {
                    let (read, _) = cell_text(&mut xml, &mut skipped)?;
                    cells.push((
                        row..row + rows,
                        columns,
                        Data::String(read),
                        Ok(Data::Empty),
                    ));
                } else if value_type.as_deref() == Some("float") {
                    let (_, shown) = cell_text(&mut xml, &mut skipped)?;
                    if let Some(value) = attr_value(&tag, "office:value")
                        .and_then(|value| value.parse().ok())
                        .filter(|value| is_zero_padded(&shown, *value))
                    {
                        cells.push((
                            row..row + rows,
                            columns,
                            Data::Float(value),
                            Ok(Data::String(shown)),
                        ));
                    }
                } else {
                    if value_type.as_deref() == Some("boolean") {
                        match attr_value(&tag, "office:boolean-value").as_deref() {
                            Some("1") => cells.push((
                                row..row + rows,
                                columns.clone(),
                                Data::Bool(false),
                                Ok(Data::Bool(true)),
                            )),
                            Some("true" | "TRUE" | "false" | "FALSE" | "0") | None => {}
                            Some(value) => cells.push((
                                row..row + rows,
                                columns.clone(),
                                Data::Bool(false),
                                Err(value.to_string()),
                            )),
                        }
                    }
                    if let Some(value) =
                        string_value.filter(|_| value_type.as_deref() == Some("error"))
                    {
                        cells.push((
                            row..row + rows,
                            columns,
                            Data::String(value),
                            Ok(Data::Empty),
                        ));
                    }
                    xml.read_to_end_into(tag.name(), &mut skipped).ok()?;
                }
            }
            Event::Eof => return None,
            _ => {}
        }
        buf.clear();
    }
}

fn is_zero_padded(shown: &str, value: f64) -> bool {
    let digits = shown.strip_prefix('-').unwrap_or(shown);
    (2..=MAX_PADDED_DIGITS).contains(&digits.len())
        && digits.starts_with('0')
        && digits.bytes().all(|digit| digit.is_ascii_digit())
        && is_exact_whole(value)
        && shown.starts_with('-') == (value < 0.0)
        && shown.parse() == Ok(value)
}

fn cell_text<R: BufRead>(xml: &mut Reader<R>, buf: &mut Vec<u8>) -> Option<(String, String)> {
    styled_text(xml, buf, &HashMap::new())
}

fn styled_text<R: BufRead>(
    xml: &mut Reader<R>,
    buf: &mut Vec<u8>,
    positions: &HashMap<String, bool>,
) -> Option<(String, String)> {
    let (mut read, mut text) = (String::new(), String::new());
    let (mut raised, mut spans) = (super::superscript::Raised::default(), Vec::new());
    let (mut read_paragraphs, mut paragraphs, mut notes, mut shapes) = (0, 0, 0usize, 0usize);
    let mut open_paragraphs = 0usize;
    loop {
        buf.clear();
        match xml.read_event_into(buf).ok()? {
            Event::Start(tag) if tag.name() == QName("office:annotation") => notes += 1,
            Event::End(tag) if tag.name() == QName("office:annotation") => {
                notes = notes.saturating_sub(1);
            }
            _ if notes > 0 => {}
            Event::End(tag)
                if matches!(
                    tag.name().as_ref(),
                    "table:table-cell" | "table:covered-table-cell"
                ) =>
            {
                return Some((read, raised.apply(text)));
            }
            Event::Text(content)
                if open_paragraphs == 0 && is_markup_whitespace(content.as_bytes()) => {}
            Event::Text(content) => {
                let content = content.xml10_content();
                read.push_str(&content);
                if shapes == 0 {
                    text.push_str(&content);
                }
            }
            Event::CData(content) => {
                let content = content.xml10_content();
                if shapes == 0 {
                    text.push_str(&content);
                }
            }
            Event::GeneralRef(reference) => {
                let character =
                    resolve_general_ref(&reference).unwrap_or(char::REPLACEMENT_CHARACTER);
                read.push(character);
                if shapes == 0 {
                    text.push(character);
                }
            }
            Event::Start(tag) if tag.name().as_ref().starts_with("draw:") => shapes += 1,
            Event::End(tag) if tag.name().as_ref().starts_with("draw:") => {
                shapes = shapes.saturating_sub(1);
            }
            Event::Start(tag) if tag.name() == QName("text:span") => {
                let is_raised = attr_value(&tag, "text:style-name")
                    .and_then(|name| positions.get(&name).copied())
                    .unwrap_or_else(|| spans.last().copied().unwrap_or(false));
                spans.push(is_raised);
                raised.set(is_raised, text.len());
            }
            Event::End(tag) if tag.name() == QName("text:span") => {
                spans.pop();
                raised.set(spans.last().copied().unwrap_or(false), text.len());
            }
            Event::End(tag) if tag.name() == QName("text:p") => {
                open_paragraphs = open_paragraphs.saturating_sub(1);
            }
            Event::Start(tag) if tag.name() == QName("text:p") => {
                open_paragraphs += 1;
                if read_paragraphs > 0 {
                    read.push('\n');
                }
                read_paragraphs += 1;
                if shapes == 0 {
                    if paragraphs > 0 {
                        text.push('\n');
                    }
                    paragraphs += 1;
                }
            }
            Event::Start(tag) if tag.name() == QName("text:s") => {
                let spaces = " ".repeat(
                    attr_value(&tag, "text:c").map_or(1, |count| count.parse().unwrap_or(0)),
                );
                read.push_str(&spaces);
                if shapes == 0 {
                    text.push_str(&spaces);
                }
            }
            Event::Start(tag) if tag.name() == QName("text:tab") => {
                read.push('\t');
                if shapes == 0 {
                    text.push('\t');
                }
            }
            Event::Start(tag) if tag.name() == QName("text:line-break") => {
                read.push('\n');
                if shapes == 0 {
                    text.push('\n');
                }
            }
            Event::Eof => return None,
            _ => {}
        }
    }
}

fn repeats(tag: &BytesStart, name: &str) -> usize {
    attr_value(tag, name)
        .and_then(|value| value.parse().ok())
        .unwrap_or(1)
}
