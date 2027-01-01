use std::collections::HashSet;
use std::io::{self, BufReader, Read};
use std::path::Path;

use quick_xml::events::{BytesStart, Event};
use quick_xml::{Reader, XmlVersion};

use super::xlsb::{read_len, read_type};
use super::{detect_workbook, resolve_sheet, sheets_by_content, utf8_parts, workbook, xls, Kind};
use crate::format::{InputFormat, SheetSelector};
use crate::read::xml_attributes::unchecked_attributes;
use crate::shared_archive::reporting_failed_reads;
use crate::IqlebError;

const HEAD_SCAN_BYTES: u64 = 1 << 20;
const BUNDLE_SHEET: u16 = 0x9C;
const BUNDLE_SHEET_BYTES: usize = 1 << 16;
const BEGIN_WS_VIEW: u16 = 0x89;
const BEGIN_SHEET_DATA: u16 = 0x91;
const RIGHT_TO_LEFT: u16 = 0x0020;
const WORKBOOK_PART: &str = "xl/workbook.bin";
const WORKBOOK_RELS_PART: &str = "xl/_rels/workbook.bin.rels";

pub(crate) fn right_to_left(
    path: &Path,
    format: InputFormat,
    selector: Option<&SheetSelector>,
) -> Result<bool, IqlebError> {
    reporting_failed_reads(path, || {
        let kind = detect_workbook(path)?.kind;
        let sheets = sheets_by_content(path, format)?;
        let sheet = resolve_sheet(path, &sheets, selector)?;
        if kind == Some(Kind::Xls) {
            return xls::Index::open(path)?
                .map_or(Ok(false), |index| xls::right_to_left(path, &sheet, &index));
        }
        let staged = utf8_parts::stage(path)?;
        let source = staged.as_ref().map_or(path, |file| file.path());
        let mirrored = match detect_workbook(source)?.kind {
            Some(Kind::Xlsx) => xlsx(source, &sheet),
            Some(Kind::Xlsb) => xlsb(source, &sheet),
            Some(Kind::Ods) => ods(source, &sheet),
            _ => None,
        };
        Ok(mirrored.unwrap_or(false))
    })
}

fn attribute(tag: &BytesStart, local: &str) -> Option<String> {
    unchecked_attributes(tag)
        .flatten()
        .find(|attribute| attribute.key.local_name().as_ref() == local)
        .and_then(|attribute| {
            attribute
                .normalized_value(XmlVersion::Explicit1_0)
                .ok()
                .map(|value| value.trim().to_owned())
        })
}

fn xlsx(path: &Path, sheet: &str) -> Option<bool> {
    let part = workbook::part_for(path, sheet).ok()??;
    let mut archive = crate::shared_archive::open(path).ok()?;
    let entry = archive.by_name(&part).ok()?;
    let mut xml = Reader::from_reader(BufReader::new(entry.take(HEAD_SCAN_BYTES)));
    let mut buf = Vec::new();
    loop {
        match xml.read_event_into(&mut buf).ok()? {
            Event::Start(tag) | Event::Empty(tag) => match tag.local_name().as_ref() {
                "sheetView" => {
                    return Some(
                        attribute(&tag, "rightToLeft")
                            .is_some_and(|value| value == "1" || value == "true"),
                    )
                }
                "sheetData" => return Some(false),
                _ => {}
            },
            Event::Eof => return Some(false),
            _ => {}
        }
        buf.clear();
    }
}

fn ods(path: &Path, sheet: &str) -> Option<bool> {
    let mut archive = crate::shared_archive::open(path).ok()?;
    let entry = archive.by_name("content.xml").ok()?;
    let mut xml = Reader::from_reader(BufReader::new(entry));
    xml.config_mut().check_end_names = false;
    let mut buf = Vec::new();
    let mut mirrored = HashSet::new();
    let mut table_style: Option<String> = None;
    loop {
        match xml.read_event_into(&mut buf).ok()? {
            Event::Start(tag) | Event::Empty(tag) => match tag.local_name().as_ref() {
                "style" if attribute(&tag, "family").as_deref() == Some("table") => {
                    table_style = attribute(&tag, "name");
                }
                "table-properties" => {
                    let rl = attribute(&tag, "writing-mode")
                        .is_some_and(|mode| mode == "rl-tb" || mode == "rl");
                    if let (true, Some(style)) = (rl, table_style.clone()) {
                        mirrored.insert(style);
                    }
                }
                "table" if attribute(&tag, "name").as_deref() == Some(sheet) => {
                    return Some(
                        attribute(&tag, "style-name")
                            .is_some_and(|style| mirrored.contains(&style)),
                    );
                }
                _ => {}
            },
            Event::End(tag) if tag.local_name().as_ref() == "style" => table_style = None,
            Event::Eof => return None,
            _ => {}
        }
        buf.clear();
    }
}

fn wide_text(body: &[u8], at: usize) -> Option<(String, usize)> {
    let count = u32::from_le_bytes(body.get(at..at + 4)?.try_into().ok()?) as usize;
    let end = (at + 4).checked_add(count.checked_mul(2)?)?;
    let units: Vec<u16> = body
        .get(at + 4..end)?
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
        .collect();
    Some((String::from_utf16_lossy(&units), end))
}

fn skip(input: &mut impl Read, length: usize) -> io::Result<()> {
    io::copy(&mut input.take(length as u64), &mut io::sink()).map(drop)
}

fn part_named(archive: &crate::shared_archive::Archive, wanted: &str) -> Option<String> {
    archive.file_names().find_map(|name| {
        let name = name.ok()?;
        name.eq_ignore_ascii_case(wanted).then(|| name.into_owned())
    })
}

fn xlsb_relationship(archive: &mut crate::shared_archive::Archive, sheet: &str) -> Option<String> {
    let name = part_named(archive, WORKBOOK_PART)?;
    let mut input = BufReader::new(archive.by_name(&name).ok()?.take(HEAD_SCAN_BYTES));
    let mut body = Vec::new();
    while let Some(kind) = read_type(&mut input).ok()? {
        let length = read_len(&mut input).ok()?;
        if kind != BUNDLE_SHEET || length > BUNDLE_SHEET_BYTES {
            skip(&mut input, length).ok()?;
            continue;
        }
        body.clear();
        (&mut input)
            .take(length.min(BUNDLE_SHEET_BYTES) as u64)
            .read_to_end(&mut body)
            .ok()?;
        let body = &body[..];
        let (relationship, next) = wide_text(body, 8)?;
        if wide_text(body, next)?.0 == sheet {
            return Some(relationship);
        }
    }
    None
}

fn xlsb_part(archive: &mut crate::shared_archive::Archive, relationship: &str) -> Option<String> {
    let name = part_named(archive, WORKBOOK_RELS_PART)?;
    let mut xml = Reader::from_reader(BufReader::new(
        archive.by_name(&name).ok()?.take(HEAD_SCAN_BYTES),
    ));
    let mut buf = Vec::new();
    loop {
        match xml.read_event_into(&mut buf).ok()? {
            Event::Start(tag) | Event::Empty(tag)
                if tag.local_name().as_ref() == "Relationship"
                    && attribute(&tag, "Id").as_deref() == Some(relationship) =>
            {
                let target = attribute(&tag, "Target")?;
                return Some(format!("xl/{target}"));
            }
            Event::Eof => return None,
            _ => {}
        }
        buf.clear();
    }
}

fn xlsb(path: &Path, sheet: &str) -> Option<bool> {
    let mut archive = crate::shared_archive::open(path).ok()?;
    let relationship = xlsb_relationship(&mut archive, sheet)?;
    let part = xlsb_part(&mut archive, &relationship)?;
    let mut input = BufReader::new(archive.by_name(&part).ok()?.take(HEAD_SCAN_BYTES));
    let mut flags = [0u8; 2];
    while let Some(kind) = read_type(&mut input).ok()? {
        let length = read_len(&mut input).ok()?;
        match kind {
            BEGIN_SHEET_DATA => return Some(false),
            BEGIN_WS_VIEW if length >= 2 => {
                input.read_exact(&mut flags).ok()?;
                return Some(u16::from_le_bytes(flags) & RIGHT_TO_LEFT != 0);
            }
            _ => skip(&mut input, length).ok()?,
        }
    }
    Some(false)
}
