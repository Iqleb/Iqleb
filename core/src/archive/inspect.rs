use std::collections::BTreeSet;
use std::path::Path;

use serde::Serialize;

use super::entry::EntryKind;
use super::error::ArchiveError;
use super::limits::ArchiveLimits;
use super::names::{normalized, top_level};
use super::pipeline::{read_failure, EntryReader};
use crate::cancel::{self, ConversionCancellation};

pub const MAX_TOP_LEVEL_NAMES: usize = 64;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
pub struct TopLevelEntry {
    pub name: String,
    pub directory: bool,
    #[cfg_attr(feature = "ts-export", ts(type = "number"))]
    pub files: u64,
    #[cfg_attr(feature = "ts-export", ts(type = "number"))]
    pub bytes: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
pub struct ArchiveInspection {
    pub format: &'static str,
    pub entries: u64,
    pub files: u64,
    pub directories: u64,
    pub symlinks: u64,
    pub hardlinks: u64,
    pub special: u64,
    pub declared_bytes: u64,
    pub compressed_bytes: Option<u64>,
    pub methods: Vec<&'static str>,
    pub encrypted: bool,
    pub top_level: Vec<String>,
    pub top_level_truncated: bool,
    pub single_root: bool,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "ts-export", ts(as = "Option<Vec<TopLevelEntry>>", optional))]
    pub top_level_entries: Vec<TopLevelEntry>,
}

pub fn inspect_archive<R: EntryReader>(
    input: &Path,
    reader: &mut R,
    limits: &ArchiveLimits,
    cancellation: &ConversionCancellation,
) -> Result<ArchiveInspection, ArchiveError> {
    let container = reader.container().clone();
    let mut inspection = ArchiveInspection {
        format: container.format,
        compressed_bytes: Some(0),
        encrypted: container.encrypted_headers,
        ..ArchiveInspection::default()
    };
    limits.check_container(input, &container)?;
    if container.encrypted_headers {
        inspection.compressed_bytes = None;
        return Ok(inspection);
    }
    let mut methods = BTreeSet::new();
    let mut roots: Vec<Vec<u8>> = Vec::new();
    let mut rows: Vec<TopLevelEntry> = Vec::new();
    let mut root_is_directory = true;
    while let Some(entry) = reader.next_entry().map_err(|e| read_failure(input, e))? {
        cancellation.checkpoint(input, cancel::DECODE)?;
        inspection.entries += 1;
        limits.check_count(input, inspection.entries)?;
        match entry.kind {
            EntryKind::File => inspection.files += 1,
            EntryKind::Directory => inspection.directories += 1,
            EntryKind::Symlink { .. } => inspection.symlinks += 1,
            EntryKind::Hardlink { .. } => inspection.hardlinks += 1,
            EntryKind::Special(_) => inspection.special += 1,
        }
        if entry.has_body() {
            inspection.declared_bytes = inspection.declared_bytes.saturating_add(entry.size);
        }
        inspection.compressed_bytes = inspection
            .compressed_bytes
            .zip(entry.compressed_size)
            .map(|(sum, size)| sum.saturating_add(size));
        inspection.encrypted |= entry.encrypted;
        methods.insert(entry.method);
        let name = normalized(&entry.name, entry.backslash_separators);
        let (root, nested) = top_level(&name);
        root_is_directory &= nested || matches!(entry.kind, EntryKind::Directory);
        if root.is_empty() {
            continue;
        }
        let at = match roots.iter().position(|seen| *seen == root) {
            Some(at) => at,
            None if roots.len() == MAX_TOP_LEVEL_NAMES => {
                inspection.top_level_truncated = true;
                continue;
            }
            None => {
                rows.push(TopLevelEntry {
                    name: String::from_utf8_lossy(&root).into_owned(),
                    ..TopLevelEntry::default()
                });
                roots.push(root);
                roots.len() - 1
            }
        };
        let row = &mut rows[at];
        row.directory |= nested || matches!(entry.kind, EntryKind::Directory);
        if matches!(entry.kind, EntryKind::File) {
            row.files += 1;
        }
        if entry.has_body() {
            row.bytes = row.bytes.saturating_add(entry.size);
        }
    }
    inspection.methods = methods.into_iter().collect();
    inspection.single_root =
        roots.len() == 1 && !inspection.top_level_truncated && root_is_directory;
    inspection.top_level = rows.iter().map(|row| row.name.clone()).collect();
    inspection.top_level_entries = rows;
    Ok(inspection)
}
