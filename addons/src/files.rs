use std::fs::{File, Metadata};
use std::io::{Error, ErrorKind, Read, Result};
use std::path::Path;

use iqleb_formats::{hex, Sha256};

#[cfg(all(test, unix))]
mod tests;

const OPEN_ATTEMPTS: u32 = 100;

fn refused(reason: &str) -> Error {
    Error::new(ErrorKind::InvalidInput, reason.to_string())
}

pub(crate) fn plain_folder(path: &Path) -> Result<()> {
    let found = std::fs::symlink_metadata(path)?;
    if !found.is_dir() {
        return Err(refused("it is a link or not a folder"));
    }
    private(&found)
}

fn open_plain(path: &Path) -> Result<File> {
    for _ in 0..OPEN_ATTEMPTS {
        let named = std::fs::symlink_metadata(path)?;
        if !named.is_file() {
            return Err(refused("it is a link or not a regular file"));
        }
        private(&named)?;
        let file = open_without_waiting(path)?;
        if same_file(&named, &file.metadata()?) {
            return Ok(file);
        }
    }
    Err(refused("it changed while it was opened"))
}

#[cfg(unix)]
fn open_without_waiting(path: &Path) -> Result<File> {
    use std::os::unix::fs::OpenOptionsExt;
    let nonblock = if cfg!(target_os = "linux") { 0o4000 } else { 4 };
    File::options().read(true).custom_flags(nonblock).open(path)
}

#[cfg(not(unix))]
fn open_without_waiting(path: &Path) -> Result<File> {
    File::open(path)
}

#[cfg(unix)]
fn private(found: &Metadata) -> Result<()> {
    use std::os::unix::fs::MetadataExt;
    if found.mode() & 0o002 != 0 {
        return Err(refused("every user of this computer can change it"));
    }
    Ok(())
}

#[cfg(not(unix))]
fn private(_: &Metadata) -> Result<()> {
    Ok(())
}

#[cfg(unix)]
fn same_file(named: &Metadata, opened: &Metadata) -> bool {
    use std::os::unix::fs::MetadataExt;
    named.dev() == opened.dev() && named.ino() == opened.ino()
}

#[cfg(not(unix))]
fn same_file(named: &Metadata, opened: &Metadata) -> bool {
    opened.is_file() && named.len() == opened.len()
}

pub(crate) fn read_plain(path: &Path, max: u64) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    open_plain(path)?.take(max + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > max {
        return Err(refused(&format!("it has more than {max} bytes")));
    }
    Ok(bytes)
}

pub(crate) fn hash_plain(path: &Path, room: &mut u64) -> Result<String> {
    let mut file = open_plain(path)?;
    let mut hash = Sha256::new();
    let mut buffer = vec![0; 1 << 16];
    loop {
        let count = file.read(&mut buffer)?;
        if count == 0 {
            return Ok(hex(&hash.finish()));
        }
        *room = room
            .checked_sub(count as u64)
            .ok_or_else(|| refused("the files of the add-on are too large together"))?;
        hash.update(&buffer[..count]);
    }
}
