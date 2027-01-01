use std::fs::{File, OpenOptions};
use std::path::Path;

use super::claimed::ClaimedFile;
use super::registry::{interrupted, live};

pub(crate) type StagedTemp = tempfile::NamedTempFile<ClaimedFile>;

pub(crate) fn staged_temp() -> std::io::Result<StagedTemp> {
    tempfile::Builder::new().make(ClaimedFile::create)
}

pub(crate) fn open_for_write(temp: &StagedTemp) -> std::io::Result<File> {
    OpenOptions::new().write(true).open(temp.path())
}

pub fn create_staged(path: &Path) -> std::io::Result<File> {
    let registry = live();
    if registry.closed {
        return Err(interrupted());
    }
    let file = File::create(path);
    drop(registry);
    file
}
