use std::collections::HashMap;
use std::io::Read;
use std::path::Path;

use super::fault::PartFault;
use super::METADATA_SCAN_BYTES;
use crate::IqlebError;

pub(crate) fn part_exists<R: Read + std::io::Seek>(
    archive: &zip::ZipArchive<R>,
    name: &str,
) -> bool {
    archive
        .index_for_name(&resolve_part(archive, name))
        .is_some()
}

#[cfg(test)]
thread_local! {
    static RESOLVE_STEPS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
pub(crate) fn resolve_steps() -> u64 {
    RESOLVE_STEPS.with(std::cell::Cell::get)
}

pub(crate) fn resolve_part<R: Read + std::io::Seek>(
    archive: &zip::ZipArchive<R>,
    name: &str,
) -> String {
    if archive.index_for_name(name).is_some() {
        return name.to_owned();
    }
    archive
        .file_names()
        .filter_map(Result::ok)
        .inspect(|_| {
            #[cfg(test)]
            RESOLVE_STEPS.with(|steps| steps.set(steps.get() + 1));
        })
        .find(|entry| entry.eq_ignore_ascii_case(name))
        .map_or_else(|| name.to_owned(), |entry| entry.into_owned())
}

pub(crate) fn resolve_parts<R: Read + std::io::Seek>(
    archive: &zip::ZipArchive<R>,
    names: &[String],
) -> Vec<String> {
    let exact = |name: &String| archive.index_for_name(name).is_some();
    let mut folded = HashMap::new();
    if !names.iter().all(exact) {
        for entry in archive.file_names().filter_map(Result::ok) {
            #[cfg(test)]
            RESOLVE_STEPS.with(|steps| steps.set(steps.get() + 1));
            folded
                .entry(entry.to_ascii_lowercase())
                .or_insert_with(|| entry.into_owned());
        }
    }
    names
        .iter()
        .map(|name| {
            if exact(name) {
                return name.clone();
            }
            folded
                .get(&name.to_ascii_lowercase())
                .cloned()
                .unwrap_or_else(|| name.clone())
        })
        .collect()
}

pub(crate) fn read_entry_checked<R: Read + std::io::Seek>(
    archive: &mut zip::ZipArchive<R>,
    path: &Path,
    name: &str,
    max: u64,
) -> Result<Option<String>, IqlebError> {
    let Some(buf) = read_bytes(archive, name, max).map_err(|fault| fault.into_read_error(path))?
    else {
        return Ok(None);
    };
    String::from_utf8(buf)
        .map(Some)
        .map_err(|error| IqlebError::read(path, format!("{name}: {error}")))
}

pub(crate) fn read_entry<R: Read + std::io::Seek>(
    archive: &mut zip::ZipArchive<R>,
    name: &str,
    max: u64,
) -> Option<String> {
    let entry = archive.by_name(&resolve_part(archive, name)).ok()?;
    let mut buf = Vec::new();
    let _ = entry
        .take(max.min(METADATA_SCAN_BYTES))
        .read_to_end(&mut buf);
    if buf.is_empty() {
        return None;
    }
    Some(String::from_utf8_lossy(&buf).into_owned())
}

fn read_bytes<R: Read + std::io::Seek>(
    archive: &mut zip::ZipArchive<R>,
    name: &str,
    max: u64,
) -> Result<Option<Vec<u8>>, PartFault> {
    let entry = match archive.by_name(&resolve_part(archive, name)) {
        Ok(entry) => entry,
        Err(zip::result::ZipError::FileNotFound) => return Ok(None),
        Err(error) => return Err(PartFault::of_zip(name, &error)),
    };
    let max = max.min(METADATA_SCAN_BYTES);
    let mut buf = Vec::new();
    entry
        .take(max.min(METADATA_SCAN_BYTES).saturating_add(1))
        .read_to_end(&mut buf)
        .map_err(|error| PartFault::of_read(name, &error))?;
    if buf.len() as u64 > max {
        return Err(PartFault::Over(format!(
            "{name} exceeds the metadata limit of {max} bytes"
        )));
    }
    Ok(Some(buf))
}

pub(crate) fn read_part<R: Read + std::io::Seek>(
    archive: &mut zip::ZipArchive<R>,
    name: &str,
    max: u64,
) -> Result<Option<String>, PartFault> {
    Ok(read_bytes(archive, name, max)?
        .filter(|buf| !buf.is_empty())
        .map(|buf| String::from_utf8_lossy(&buf).into_owned()))
}
