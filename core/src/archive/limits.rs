use std::path::Path;

use super::entry::{ContainerInfo, Entry};
use super::error::Refusal;
use super::names::shown;
use crate::document_security::expansion_ceiling;

pub const MAX_ENTRIES: u64 = 1_000_000;
pub const MAX_TOTAL_BYTES: u64 = 64 << 30;
pub const MAX_ENTRY_BYTES: u64 = 16 << 30;
pub const MAX_NAME_BYTES: usize = 4096;
pub const MAX_HARDLINK_BYTES: u64 = 256 << 20;
const TAR_ENTRY_FRAMING_BYTES: u64 = 1024;
const TAR_TRAILER_BYTES: u64 = 11 * 1024;
const TAR_FRAMING_CEILING: u64 = 1 << 30;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ArchiveLimits {
    pub max_entries: u64,
    pub max_total_bytes: u64,
    pub max_entry_bytes: u64,
    pub max_name_bytes: usize,
    pub max_hardlink_bytes: u64,
    pub memory_bytes: Option<usize>,
}

impl Default for ArchiveLimits {
    fn default() -> Self {
        Self {
            max_entries: MAX_ENTRIES,
            max_total_bytes: MAX_TOTAL_BYTES,
            max_entry_bytes: MAX_ENTRY_BYTES,
            max_name_bytes: MAX_NAME_BYTES,
            max_hardlink_bytes: MAX_HARDLINK_BYTES,
            memory_bytes: None,
        }
    }
}

impl ArchiveLimits {
    pub(super) fn check_container(&self, path: &Path, info: &ContainerInfo) -> Result<(), Refusal> {
        let path = path.display().to_string();
        if info.multi_volume {
            return Err(Refusal::MultiVolume { path });
        }
        if info.self_extracting {
            return Err(Refusal::SelfExtracting { path });
        }
        if info
            .declared_entries
            .is_some_and(|count| count > self.max_entries)
        {
            return Err(Refusal::EntryCount {
                path,
                limit: self.max_entries,
            });
        }
        if let Some(bytes) = info
            .declared_bytes
            .filter(|bytes| *bytes > self.max_total_bytes)
        {
            return Err(Refusal::TotalBytes {
                path,
                bytes,
                limit: self.max_total_bytes,
            });
        }
        Ok(())
    }

    pub(super) fn tar_stream_cap(&self) -> u64 {
        self.max_entries
            .saturating_mul(TAR_ENTRY_FRAMING_BYTES)
            .saturating_add(TAR_TRAILER_BYTES)
            .min(TAR_FRAMING_CEILING)
            .saturating_add(self.max_total_bytes)
    }

    pub(super) fn check_count(&self, path: &Path, count: u64) -> Result<(), Refusal> {
        if count > self.max_entries {
            return Err(Refusal::EntryCount {
                path: path.display().to_string(),
                limit: self.max_entries,
            });
        }
        Ok(())
    }

    pub(super) fn check_entry(
        &self,
        path: &Path,
        entry: &Entry,
        declared_total: u64,
    ) -> Result<(), Refusal> {
        let ceiling = entry
            .compressed_size
            .map_or(self.max_entry_bytes, |compressed| {
                expansion_ceiling(compressed, self.max_entry_bytes)
            });
        if entry.size > ceiling {
            return Err(Refusal::EntryBytes {
                path: path.display().to_string(),
                entry: shown(&entry.name),
                bytes: entry.size,
                ceiling,
            });
        }
        if declared_total > self.max_total_bytes {
            return Err(Refusal::TotalBytes {
                path: path.display().to_string(),
                bytes: declared_total,
                limit: self.max_total_bytes,
            });
        }
        Ok(())
    }
}
