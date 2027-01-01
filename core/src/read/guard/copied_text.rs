use std::path::Path;

use super::{human_bytes, MAX_RESOLVED_TEXT_RATIO, MIN_RESOLVED_TEXT_BYTES};
use crate::IqlebError;

#[cfg(test)]
thread_local! {
    pub(crate) static TEST_FLOOR: std::cell::Cell<Option<u64>> = const { std::cell::Cell::new(None) };
}

pub(crate) struct CopiedText {
    path: String,
    source: &'static str,
    file_len: u64,
    ceiling: u64,
    copied: u64,
}

impl CopiedText {
    pub(crate) fn new(path: &Path, source: &'static str, file_len: u64) -> Self {
        #[cfg(test)]
        let floor = TEST_FLOOR
            .with(std::cell::Cell::get)
            .unwrap_or(MIN_RESOLVED_TEXT_BYTES);
        #[cfg(not(test))]
        let floor = MIN_RESOLVED_TEXT_BYTES;
        Self {
            path: path.display().to_string(),
            source,
            file_len,
            ceiling: file_len.saturating_mul(MAX_RESOLVED_TEXT_RATIO).max(floor),
            copied: 0,
        }
    }

    pub(crate) fn add(&mut self, bytes: u64) -> Result<(), IqlebError> {
        self.copied = self.copied.saturating_add(bytes);
        if self.copied <= self.ceiling {
            return Ok(());
        }
        Err(IqlebError::DecompressionBomb {
            path: self.path.clone(),
            expanded: format!(
                "more than {} of cell text copied from {}, {} times the size of this {} file",
                human_bytes(self.ceiling),
                self.source,
                self.copied / self.file_len.max(1),
                human_bytes(self.file_len)
            ),
            limit: human_bytes(self.ceiling),
        })
    }
}
