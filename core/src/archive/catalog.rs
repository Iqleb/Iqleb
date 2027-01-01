use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use super::entry::{Entry, EntryKind};
use super::error::{NameProblem, Refusal};
use super::names::{check_name, folded, is_windows_reserved, key, normalized, shown};

const NAME_OVERHEAD_BYTES: usize = 64;

#[derive(Default)]
pub(super) struct Catalog {
    files: BTreeMap<Vec<u8>, Option<u64>>,
    folded: BTreeSet<Vec<u8>>,
    pub(super) bytes: usize,
    pub(super) reserved: u64,
    pub(super) collisions: u64,
}

impl Catalog {
    pub(super) fn admit(
        &mut self,
        path: &Path,
        entry: &Entry,
        max_name_bytes: usize,
    ) -> Result<Vec<u8>, Refusal> {
        let refuse = |problem| Refusal::Name {
            path: path.display().to_string(),
            entry: shown(&entry.name),
            problem,
        };
        let name = normalized(&entry.name, entry.backslash_separators);
        check_name(&name, max_name_bytes).map_err(refuse)?;
        let key = key(&name);
        if self.files.contains_key(&key) {
            return Err(refuse(NameProblem::Duplicate));
        }
        let folded = folded(&key);
        self.bytes += key.len() + folded.len() + NAME_OVERHEAD_BYTES;
        if !self.folded.insert(folded) {
            self.collisions += 1;
        }
        if is_windows_reserved(&name) {
            self.reserved += 1;
        }
        let size = matches!(entry.kind, EntryKind::File).then_some(entry.size);
        self.files.insert(key, size);
        Ok(name)
    }

    pub(super) fn link(&mut self, name: &[u8], target: &[u8], backslash: bool) -> Option<u64> {
        let target = normalized(target, backslash);
        let size = (*self.files.get(&key(&target))?)?;
        self.files.insert(key(name), Some(size));
        Some(size)
    }
}
