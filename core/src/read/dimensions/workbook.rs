use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::path::Path;
use std::sync::Arc;

use quick_xml::events::{BytesStart, Event};
use quick_xml::Reader as XmlReader;
use quick_xml::XmlVersion;

use super::relationships::{
    part_spellings, relationship_ids, relationship_targets, rels_part, sheet_kinds, sheet_rid,
    sheet_target,
};
use super::{checked_workbook_part, read_entry_checked, read_part, PartFault, METADATA_SCAN_BYTES};
use crate::read::excel::shared_strings::unescape_excel_control_chars;
use crate::{Detail, IqlebError, Ours, Sheet, SheetKind};

pub(crate) fn workbook_sheet_list(path: &Path) -> Result<Arc<Vec<Sheet>>, IqlebError> {
    let memo = crate::shared_archive::memo(path);
    if let Some(sheets) = memo.as_ref().and_then(|memo| memo.sheets.get()) {
        return Ok(Arc::clone(sheets));
    }
    let Ok(mut archive) = crate::shared_archive::open(path) else {
        return Ok(Arc::default());
    };
    let workbook_part =
        checked_workbook_part(&mut archive).map_err(|fault| fault.into_error(path))?;
    let (dir, file) = workbook_part
        .rsplit_once('/')
        .unwrap_or(("", workbook_part.as_str()));
    let Some(workbook) =
        read_entry_checked(&mut archive, path, &workbook_part, METADATA_SCAN_BYTES)?
    else {
        return Ok(Arc::default());
    };
    let sheets = workbook_sheets(&workbook).map_err(|error| {
        IqlebError::read_ours(
            path,
            format!("{workbook_part}: {error}"),
            Detail::read_refused,
        )
    })?;
    let rels = read_part(&mut archive, &rels_part(dir, file), METADATA_SCAN_BYTES)
        .map_err(|fault| fault.into_error(path))?;
    let kinds = rels.as_deref().map(sheet_kinds).unwrap_or_default();
    let targets = rels
        .as_deref()
        .and_then(relationship_targets)
        .unwrap_or_default();
    let ids = rels.as_deref().map(relationship_ids).unwrap_or_default();
    let names: HashSet<String> = archive
        .file_names()
        .filter_map(Result::ok)
        .map(|name| name.to_ascii_lowercase())
        .collect();
    let part_of = |rid: &str, target: &str| sheet_target(rid, target, dir).and_then(Result::ok);
    let has_part = |rid: &str| match targets.get(rid) {
        Some(target) => part_of(rid, target).is_none_or(|part| {
            part_spellings(&part).any(|spelling| names.contains(&spelling.to_ascii_lowercase()))
        }),
        None => ids.contains(rid),
    };
    let first_listed = sheets.first().cloned();
    let mut present: HashMap<String, bool> = HashMap::new();
    let sheets: Vec<Sheet> = sheets
        .into_iter()
        .filter(|(_, rid, _)| {
            kinds.contains_key(rid) || *present.entry(rid.clone()).or_insert_with(|| has_part(rid))
        })
        .map(|(name, rid, hidden)| Sheet {
            name,
            kind: kinds.get(&rid).copied().unwrap_or(SheetKind::Worksheet),
            hidden,
        })
        .collect();
    if let (true, Some((name, rid, _))) = (sheets.is_empty(), first_listed) {
        let reason = match targets.get(&rid) {
            _ if rid.is_empty() => "its relationship ID is empty".to_owned(),
            Some(target) => format!(
                "relationship {rid} names the missing part {}",
                part_of(&rid, target).unwrap_or_else(|| target.clone())
            ),
            None => format!("relationship {rid} does not exist"),
        };
        return Err(IqlebError::ReadFailed {
            path: path.display().to_string(),
            detail: Detail::ours(Ours::WorkbookDamaged {
                message: format!("{workbook_part}: sheet '{name}' has no part to read: {reason}"),
            }),
        });
    }
    let sheets = Arc::new(sheets);
    if let Some(memo) = memo {
        let _ = memo.sheets.set(Arc::clone(&sheets));
    }
    Ok(sheets)
}

thread_local! {
    static WORKBOOK_PART_READS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

pub(crate) fn workbook_part_reads() -> usize {
    WORKBOOK_PART_READS.with(std::cell::Cell::get)
}

fn count_workbook_part_read() {
    WORKBOOK_PART_READS.with(|reads| reads.set(reads.get() + 1));
}

pub(crate) fn sheet_part<R: Read + std::io::Seek>(
    archive: &mut zip::ZipArchive<R>,
    sheet: &str,
) -> Result<Option<String>, PartFault> {
    let workbook_part = checked_workbook_part(archive)?;
    let (dir, file) = workbook_part
        .rsplit_once('/')
        .unwrap_or(("", workbook_part.as_str()));
    count_workbook_part_read();
    let Some(workbook) = read_part(archive, &workbook_part, METADATA_SCAN_BYTES)? else {
        return Ok(None);
    };
    let Some(rid) = sheet_rid(&workbook, sheet) else {
        return Ok(None);
    };
    let Some(rels) = read_part(archive, &rels_part(dir, file), METADATA_SCAN_BYTES)? else {
        return Ok(None);
    };
    let Some(target) = relationship_targets(&rels).and_then(|mut targets| targets.remove(&rid))
    else {
        return Ok(None);
    };
    sheet_target(&rid, &target, dir)
        .transpose()
        .map_err(PartFault::Rejected)
}

pub(crate) fn shared_sheet_part(
    path: &Path,
    archive: &mut crate::shared_archive::Archive,
    sheet: &str,
) -> Result<Option<String>, IqlebError> {
    match crate::shared_archive::memo(path) {
        Some(memo) => match memo.parts.get_or_init(|| sheet_parts(archive)) {
            Ok(parts) => parts.get(sheet).cloned().transpose(),
            Err(fault) => Err(fault.clone()),
        },
        None => sheet_part(archive, sheet),
    }
    .map_err(|fault| fault.into_error(path))
}

pub(crate) fn all_sheet_parts(path: &Path) -> Vec<String> {
    let Ok(mut archive) = crate::shared_archive::open(path) else {
        return Vec::new();
    };
    shared_sheet_parts(path, &mut archive)
        .into_values()
        .filter_map(Result::ok)
        .collect()
}

pub(crate) fn shared_sheet_parts(
    path: &Path,
    archive: &mut crate::shared_archive::Archive,
) -> HashMap<String, Result<String, PartFault>> {
    match crate::shared_archive::memo(path) {
        Some(memo) => memo.parts.get_or_init(|| sheet_parts(archive)).clone(),
        None => sheet_parts(archive),
    }
    .unwrap_or_default()
}

pub(crate) type SheetParts = Result<HashMap<String, Result<String, PartFault>>, PartFault>;

fn sheet_parts<R: Read + std::io::Seek>(archive: &mut zip::ZipArchive<R>) -> SheetParts {
    let workbook_part = checked_workbook_part(archive)?;
    let (dir, file) = workbook_part
        .rsplit_once('/')
        .unwrap_or(("", workbook_part.as_str()));
    let mut parts = HashMap::new();
    count_workbook_part_read();
    let Some(workbook) = read_part(archive, &workbook_part, METADATA_SCAN_BYTES)? else {
        return Ok(parts);
    };
    let Ok(sheets) = workbook_sheets(&workbook) else {
        return Ok(parts);
    };
    let Some(rels) = read_part(archive, &rels_part(dir, file), METADATA_SCAN_BYTES)? else {
        return Ok(parts);
    };
    let Some(targets) = relationship_targets(&rels) else {
        return Ok(parts);
    };
    let mut seen = HashSet::new();
    let mut resolved: HashMap<String, Option<Result<String, String>>> = HashMap::new();
    for (name, rid, _) in sheets {
        if seen.insert(name.clone()) {
            let part = resolved.entry(rid).or_insert_with_key(|rid| {
                targets
                    .get(rid)
                    .and_then(|target| sheet_target(rid, target, dir))
            });
            if let Some(part) = part.clone() {
                parts.insert(name, part.map_err(PartFault::Rejected));
            }
        }
    }
    Ok(parts)
}

pub(super) fn workbook_sheets(xml: &str) -> Result<Vec<(String, String, bool)>, String> {
    if !xml.chars().all(xml_character) {
        return Err("invalid XML character".into());
    }
    let mut reader = XmlReader::from_str(xml);
    reader.config_mut().expand_empty_elements = true;
    let mut stack: Vec<String> = Vec::new();
    let mut root_seen = false;
    let mut sheets = Vec::new();
    let mut names = HashSet::new();
    loop {
        match reader.read_event().map_err(|error| error.to_string())? {
            Event::Start(tag) => {
                let name = tag.local_name().as_ref().to_owned();
                if stack.is_empty() {
                    if root_seen || name != "workbook" {
                        return Err("expected a single workbook root element".into());
                    }
                    root_seen = true;
                }
                if name == "sheet"
                    && stack.len() == 2
                    && stack[0] == "workbook"
                    && stack[1] == "sheets"
                {
                    let (sheet_name, rid, hidden) = workbook_sheet_attributes(&tag)?;
                    if !names.insert(sheet_name.clone()) {
                        return Err("duplicate sheet name".into());
                    }
                    sheets.push((sheet_name, rid, hidden));
                } else {
                    for attribute in tag.attributes() {
                        let attribute = attribute.map_err(|error| error.to_string())?;
                        let value = attribute
                            .normalized_value(XmlVersion::Explicit1_0)
                            .map_err(|error| error.to_string())?;
                        if !value.chars().all(xml_character) {
                            return Err("invalid XML character reference".into());
                        }
                    }
                }
                stack.push(name);
            }
            Event::End(tag) => {
                if stack.pop().as_deref() != Some(tag.local_name().as_ref()) {
                    return Err("mismatched workbook XML element".into());
                }
            }
            Event::Text(text) => {
                let value = text.xml10_content();
                let value =
                    quick_xml::escape::unescape(&value).map_err(|error| error.to_string())?;
                if !value.chars().all(xml_character)
                    || (stack.is_empty() && !value.trim().is_empty())
                {
                    return Err("invalid workbook XML text".into());
                }
            }
            Event::CData(_) if stack.is_empty() => {
                return Err("workbook XML contains text outside the root element".into());
            }
            Event::DocType(_) => return Err("workbook XML must not contain a DTD".into()),
            Event::Eof => {
                if !root_seen || !stack.is_empty() {
                    return Err("incomplete workbook XML".into());
                }
                return Ok(sheets);
            }
            _ => {}
        }
    }
}

fn workbook_sheet_attributes(tag: &BytesStart<'_>) -> Result<(String, String, bool), String> {
    let mut name = None;
    let mut rid = None;
    let mut hidden = false;
    for attribute in tag.attributes() {
        let attribute = attribute.map_err(|error| error.to_string())?;
        let value = attribute
            .normalized_value(XmlVersion::Explicit1_0)
            .map_err(|error| error.to_string())?;
        if !value.chars().all(xml_character) {
            return Err("invalid XML character reference".into());
        }
        match attribute.key.decompose() {
            (local, None) if local.as_ref() == "name" => {
                name = Some(unescape_excel_control_chars(&value).into_owned())
            }
            (local, Some(_)) if local.as_ref() == "id" => rid = Some(value.into_owned()),
            (local, None) if local.as_ref() == "state" => {
                hidden = matches!(value.as_ref(), "hidden" | "veryHidden")
            }
            _ => {}
        }
    }
    match (name, rid) {
        (Some(name), Some(rid)) if !name.is_empty() => Ok((name, rid, hidden)),
        _ => Err("sheet is missing a name or relationship ID".into()),
    }
}

fn xml_character(c: char) -> bool {
    matches!(c as u32, 0x9 | 0xA | 0xD | 0x20..=0xD7FF | 0xE000..=0xFFFD | 0x10000..=0x10FFFF)
}
