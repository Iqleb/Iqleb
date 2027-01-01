use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use iqleb_core::InputFormat;

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum InputLookup {
    Known,
    Missing,
    Unknown,
}

#[derive(Default)]
struct Recorded {
    canonical: HashSet<PathBuf>,
    raw: HashSet<String>,
}

#[derive(Default)]
pub(crate) struct KnownInputs(Mutex<Recorded>);

impl KnownInputs {
    pub(crate) fn record(&self, path: &Path) -> bool {
        let regular = std::fs::canonicalize(path)
            .ok()
            .filter(|canonical| canonical.is_file() || crate::inputs::is_bundle_dir(canonical));
        let Some(canonical) = regular else {
            return false;
        };
        if readable(path) && readable(&canonical) {
            let mut known = self.0.lock().unwrap_or_else(PoisonError::into_inner);
            known.canonical.insert(canonical);
            known.raw.insert(path.display().to_string());
        }
        true
    }

    pub(crate) fn record_all(&self, paths: &[String]) {
        for path in paths {
            self.record(Path::new(path));
        }
    }

    pub(crate) fn lookup(&self, path: &str) -> InputLookup {
        let known = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        match std::fs::canonicalize(path) {
            Ok(canonical)
                if readable(Path::new(path))
                    && known.canonical.contains(&canonical)
                    && (canonical.is_file() || crate::inputs::is_bundle_dir(&canonical)) =>
            {
                InputLookup::Known
            }
            Ok(_) => InputLookup::Unknown,
            Err(_) if known.raw.contains(path) => InputLookup::Missing,
            Err(_) => InputLookup::Unknown,
        }
    }
}

fn readable(path: &Path) -> bool {
    InputFormat::from_path(path).is_ok()
}

pub(crate) fn record_inputs(app: &tauri::AppHandle, inputs: &[String]) {
    use tauri::Manager;
    app.state::<KnownInputs>().record_all(inputs);
}

#[cfg(test)]
mod tests;
