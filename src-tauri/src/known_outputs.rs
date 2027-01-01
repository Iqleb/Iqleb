use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Mutex;

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum OutputLookup {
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
pub(crate) struct KnownOutputs(Mutex<Recorded>);

impl KnownOutputs {
    pub(crate) fn record(&self, path: PathBuf) {
        let raw = path.display().to_string();
        let stored = std::fs::canonicalize(&path).unwrap_or(path);
        let mut recorded = self.0.lock().unwrap();
        recorded.canonical.insert(stored);
        recorded.raw.insert(raw);
    }

    pub(crate) fn lookup(&self, path: &str) -> OutputLookup {
        let recorded = self.0.lock().unwrap();
        match std::fs::canonicalize(path) {
            Ok(canonical) if recorded.canonical.contains(&canonical) => OutputLookup::Known,
            Ok(_) => OutputLookup::Unknown,
            Err(_) if recorded.raw.contains(path) => OutputLookup::Missing,
            Err(_) => OutputLookup::Unknown,
        }
    }
}

#[cfg(test)]
mod tests;
