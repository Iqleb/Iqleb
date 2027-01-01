use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use serde_json::{Map, Value};

pub(crate) const SAVE_TO_FIELD: &str = "saveTo";
pub(crate) const RECENT_FOLDERS_FIELD: &str = "recentFolders";

#[derive(Default)]
pub(crate) struct KnownFolders(Mutex<HashSet<PathBuf>>);

impl KnownFolders {
    pub(crate) fn record(&self, folder: &Path) {
        if folder.is_absolute() {
            self.0
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .insert(folder.to_path_buf());
        }
    }

    pub(crate) fn knows(&self, folder: &Path) -> bool {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .contains(folder)
    }

    pub(crate) fn record_stored(&self, settings: &Map<String, Value>) {
        let recent = settings
            .get(RECENT_FOLDERS_FIELD)
            .and_then(Value::as_array)
            .into_iter()
            .flatten();
        for folder in settings.get(SAVE_TO_FIELD).into_iter().chain(recent) {
            if let Some(folder) = folder.as_str() {
                self.record(Path::new(folder));
            }
        }
    }

    pub(crate) fn keep_known(&self, patch: &mut Value) {
        let Some(patch) = patch.as_object_mut() else {
            return;
        };
        let known = |folder: &Value| folder.as_str().is_some_and(|f| self.knows(Path::new(f)));
        if patch
            .get(SAVE_TO_FIELD)
            .is_some_and(|folder| !folder.is_null() && !known(folder))
        {
            patch.remove(SAVE_TO_FIELD);
        }
        match patch.get_mut(RECENT_FOLDERS_FIELD) {
            Some(Value::Array(recent)) => recent.retain(known),
            Some(_) => {
                patch.remove(RECENT_FOLDERS_FIELD);
            }
            None => {}
        }
    }
}

#[cfg(test)]
mod tests;
