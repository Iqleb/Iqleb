use std::collections::hash_map::Entry;
use std::collections::{HashMap, HashSet};
use std::io::Read;

use quick_xml::events::Event;
use quick_xml::Reader as XmlReader;
use quick_xml::XmlVersion;

use super::workbook::workbook_sheets;
use super::{attr, element_tags, part_exists, read_part, PartFault, METADATA_SCAN_BYTES};
use crate::read::xml_attributes::{first_attributes, unchecked_attributes};
use crate::SheetKind;

pub(super) fn sheet_target(rid: &str, target: &str, dir: &str) -> Option<Result<String, String>> {
    super::work_count::count(target.len() + dir.len() + 1);
    normalize_part(target, dir).map(|part| {
        part.map_err(|()| format!("relationship {rid} target '{target}' leaves the package"))
    })
}

pub(super) fn rels_part(dir: &str, file: &str) -> String {
    if dir.is_empty() {
        format!("_rels/{file}.rels")
    } else {
        format!("{dir}/_rels/{file}.rels")
    }
}

pub(super) fn relationship_ids(rels_xml: &str) -> HashSet<String> {
    let mut reader = XmlReader::from_str(rels_xml);
    let mut ids = HashSet::new();
    while let Ok(event) = reader.read_event() {
        match event {
            Event::Start(tag) | Event::Empty(tag)
                if tag.local_name().as_ref() == "Relationship" =>
            {
                let id = unchecked_attributes(&tag)
                    .flatten()
                    .find(|a| a.key.as_ref() == "Id");
                let value = id.and_then(|a| a.normalized_value(XmlVersion::Explicit1_0).ok());
                ids.extend(value.map(|value| value.into_owned()));
            }
            Event::Eof => break,
            _ => {}
        }
    }
    ids
}

pub(super) fn part_spellings(part: &str) -> impl Iterator<Item = String> {
    super::work_count::count(part.len() + 1);
    let slashed = part.replace('\\', "/");
    [percent_decoded(&slashed), slashed].into_iter()
}

const MAX_PREALLOCATED_PART_NAME: usize = 1 << 16;

fn percent_decoded(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len().min(MAX_PREALLOCATED_PART_NAME));
    let mut at = 0;
    while at < bytes.len() {
        let escaped = bytes
            .get(at + 1..at + 3)
            .filter(|_| bytes[at] == b'%')
            .and_then(|hex| u8::from_str_radix(std::str::from_utf8(hex).ok()?, 16).ok());
        decoded.push(escaped.unwrap_or(bytes[at]));
        at += if escaped.is_some() { 3 } else { 1 };
    }
    String::from_utf8_lossy(&decoded).into_owned()
}

pub(super) fn relationship_targets(rels_xml: &str) -> Option<HashMap<String, String>> {
    let mut reader = XmlReader::from_str(rels_xml);
    let mut targets = HashMap::new();
    let mut ambiguous = HashSet::new();
    loop {
        match reader.read_event().ok()? {
            Event::Start(tag) | Event::Empty(tag)
                if tag.local_name().as_ref() == "Relationship" =>
            {
                let mut id = None;
                let mut target = None;
                for attribute in tag.attributes() {
                    let attribute = attribute.ok()?;
                    let value = attribute.normalized_value(XmlVersion::Explicit1_0).ok()?;
                    match attribute.key.as_ref() {
                        "Id" => id = Some(value.into_owned()),
                        "Target" => target = Some(value.into_owned()),
                        _ => {}
                    }
                }
                if let Some(id) = id {
                    match targets.entry(id) {
                        Entry::Occupied(taken) => {
                            ambiguous.insert(taken.key().clone());
                        }
                        Entry::Vacant(slot) => {
                            if let Some(target) = target {
                                slot.insert(target);
                            }
                        }
                    }
                }
            }
            Event::Eof => {
                targets.retain(|id, _| !ambiguous.contains(id));
                return Some(targets);
            }
            _ => {}
        }
    }
}

const DEFAULT_WORKBOOK_PART: &str = "xl/workbook.xml";

pub(crate) fn checked_workbook_part<R: Read + std::io::Seek>(
    archive: &mut zip::ZipArchive<R>,
) -> Result<String, PartFault> {
    let Some(rels) = read_part(archive, "_rels/.rels", METADATA_SCAN_BYTES)? else {
        return Ok(DEFAULT_WORKBOOK_PART.to_owned());
    };
    match related_target(&rels, "/officeDocument", "") {
        Some(Err(detail)) => Err(PartFault::Rejected(detail)),
        Some(Ok(part)) if part_exists(archive, &part) => Ok(part),
        _ => Ok(DEFAULT_WORKBOOK_PART.to_owned()),
    }
}

#[derive(Clone)]
pub(crate) struct RelatedParts {
    pub(crate) strings: String,
    pub(crate) styles: String,
}

pub(crate) fn related_parts<R: Read + std::io::Seek>(
    archive: &mut zip::ZipArchive<R>,
) -> Result<RelatedParts, PartFault> {
    let workbook_part = checked_workbook_part(archive)?;
    let (dir, file) = workbook_part
        .rsplit_once('/')
        .unwrap_or(("", workbook_part.as_str()));
    let rels = read_part(archive, &rels_part(dir, file), METADATA_SCAN_BYTES)?.unwrap_or_default();
    let (mut strings, mut styles) = (None, None);
    for tag in element_tags(&rels, "<Relationship") {
        let slot = match attr(tag, "Type") {
            Some(kind) if kind.ends_with("/sharedStrings") => &mut strings,
            Some(kind) if kind.ends_with("/styles") => &mut styles,
            _ => continue,
        };
        if slot.is_none() {
            *slot = attr(tag, "Target")
                .and_then(|target| sheet_target(attr(tag, "Id").unwrap_or_default(), target, dir));
        }
        if strings.is_some() && styles.is_some() {
            break;
        }
    }
    let present = |found: Option<Result<String, String>>, fallback: &str| match found {
        Some(Err(detail)) => Err(PartFault::Rejected(detail)),
        Some(Ok(part)) if part_exists(archive, &part) => Ok(part),
        Some(Ok(part))
            if !part_exists(archive, fallback)
                && !part_spellings(&part).any(|spelling| part_exists(archive, &spelling)) =>
        {
            Err(PartFault::Damaged(format!(
                "{part}: the part is not in the package"
            )))
        }
        _ => Ok(fallback.to_owned()),
    };
    Ok(RelatedParts {
        strings: present(strings, "xl/sharedStrings.xml")?,
        styles: present(styles, "xl/styles.xml")?,
    })
}

pub(super) fn related_target(rels: &str, kind: &str, dir: &str) -> Option<Result<String, String>> {
    element_tags(rels, "<Relationship").find_map(|tag| {
        if !attr(tag, "Type")?.ends_with(kind) {
            return None;
        }
        sheet_target(
            attr(tag, "Id").unwrap_or_default(),
            attr(tag, "Target")?,
            dir,
        )
    })
}

pub(super) fn sheet_rid(workbook_xml: &str, sheet: &str) -> Option<String> {
    workbook_sheets(workbook_xml)
        .ok()?
        .into_iter()
        .find_map(|(name, rid, _)| (name == sheet).then_some(rid))
}

fn is_macro_type(value: &str) -> bool {
    let value = value.to_ascii_lowercase();
    ["/macrosheet", "/xlmacrosheet", "/xlintlmacrosheet"]
        .iter()
        .any(|suffix| value.ends_with(suffix))
}

pub(super) fn sheet_kinds(rels_xml: &str) -> HashMap<String, SheetKind> {
    let mut reader = XmlReader::from_str(rels_xml);
    let mut kinds = HashMap::new();
    while let Ok(event) = reader.read_event() {
        match event {
            Event::Start(tag) | Event::Empty(tag)
                if tag.local_name().as_ref() == "Relationship" =>
            {
                let mut id = None;
                let mut kind = SheetKind::Worksheet;
                for attribute in first_attributes(&tag) {
                    match attribute.key.as_ref() {
                        "Id" => {
                            id = attribute
                                .normalized_value(XmlVersion::Explicit1_0)
                                .ok()
                                .map(|value| value.into_owned())
                        }
                        "Type" if attribute.value.ends_with("/chartsheet") => {
                            kind = SheetKind::Chart
                        }
                        "Type" if attribute.value.ends_with("/dialogsheet") => {
                            kind = SheetKind::Dialog
                        }
                        "Type" if is_macro_type(&attribute.value) => kind = SheetKind::Macro,
                        _ => {}
                    }
                }
                if let Some(id) = id.filter(|_| !kind.holds_cells()) {
                    kinds.insert(id, kind);
                }
            }
            Event::Eof => break,
            _ => {}
        }
    }
    kinds
}

pub(super) fn normalize_part(target: &str, base: &str) -> Option<Result<String, ()>> {
    if target.contains("://") {
        return None;
    }
    let cleaned = target.trim();
    let joined = if let Some(rest) = cleaned.strip_prefix('/') {
        rest.to_owned()
    } else if base.is_empty() {
        cleaned.to_owned()
    } else {
        format!("{base}/{cleaned}")
    };
    let mut segments = Vec::new();
    for segment in joined.split('/') {
        match segment {
            "." => {}
            ".." if segments.pop().is_none() => return Some(Err(())),
            ".." => {}
            _ => segments.push(segment),
        }
    }
    Some(Ok(segments.join("/")))
}
