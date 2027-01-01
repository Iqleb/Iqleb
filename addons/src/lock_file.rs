use std::collections::BTreeMap;
use std::fs::{File, OpenOptions, TryLockError};
use std::io::{Error, ErrorKind, Result, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

const NAME: &str = "addons.lock.json";
const GUARD: &str = "addons.lock";
const STAGED: &str = "addons.lock.json.new";
const MAX_BYTES: u64 = 4 << 20;
const WAIT: Duration = Duration::from_secs(10);

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct State {
    pub version: u32,
    pub on: bool,
    pub enabled: BTreeMap<String, Pinned>,
    pub preferred: BTreeMap<String, String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Pinned {
    pub manifest: String,
    pub files: BTreeMap<String, String>,
    pub routes: Vec<String>,
    pub program: Option<PathBuf>,
    pub changed: bool,
}

pub(crate) fn path(root: &Path) -> PathBuf {
    root.join(NAME)
}

pub(crate) fn read(root: &Path) -> Result<State> {
    let bytes = match crate::files::read_plain(&path(root), MAX_BYTES) {
        Err(error) if is_absent(&error) => return Ok(empty()),
        bytes => bytes?,
    };
    let damaged = |reason: String| Error::new(ErrorKind::InvalidData, reason);
    let unreadable = |error: serde_json::Error| damaged(format!("it is damaged: {error}"));
    let Versioned { version } = serde_json::from_slice(&bytes).map_err(unreadable)?;
    if version != 1 {
        return Err(damaged("it was written by a newer Iqleb".to_string()));
    }
    serde_json::from_slice(&bytes).map_err(unreadable)
}

fn is_absent(error: &Error) -> bool {
    matches!(error.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory)
}

pub(crate) fn is_out_of_reach(root: &Path) -> bool {
    std::fs::symlink_metadata(path(root))
        .is_err_and(|error| error.kind() == ErrorKind::PermissionDenied)
}

#[derive(Deserialize)]
struct Versioned {
    version: u32,
}

fn empty() -> State {
    State {
        version: 1,
        ..State::default()
    }
}

pub(crate) fn update(
    root: &Path,
    change: impl FnOnce(&mut State) -> std::result::Result<(), crate::StoreError>,
) -> std::result::Result<(), crate::StoreError> {
    let fail = |error| crate::StoreError::io(&path(root), &error);
    create_private_folder(root).map_err(fail)?;
    let _guard = guard(root).map_err(fail)?;
    let before = read(root).map_err(fail)?;
    let mut state = before.clone();
    change(&mut state)?;
    if state != before {
        write(root, &state).map_err(fail)?;
    }
    Ok(())
}

fn guard(root: &Path) -> Result<File> {
    let file = private_options()
        .create(true)
        .truncate(false)
        .open(root.join(GUARD))?;
    let deadline = Instant::now() + WAIT;
    loop {
        match file.try_lock() {
            Ok(()) => return Ok(file),
            Err(TryLockError::WouldBlock) if Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(20));
            }
            Err(TryLockError::WouldBlock) => {
                return Err(Error::new(
                    ErrorKind::WouldBlock,
                    "another Iqleb is changing it",
                ));
            }
            Err(TryLockError::Error(error)) => return Err(error),
        }
    }
}

fn write(root: &Path, state: &State) -> Result<()> {
    let mut text = serde_json::to_vec_pretty(state)?;
    text.push(b'\n');
    if text.len() as u64 > MAX_BYTES {
        return Err(Error::other("too many add-ons are enabled; disable one"));
    }
    let staged = root.join(STAGED);
    match std::fs::remove_file(&staged) {
        Err(error) if error.kind() != ErrorKind::NotFound => return Err(error),
        _ => {}
    }
    let mut file = private_options().create_new(true).open(&staged)?;
    file.write_all(&text)?;
    file.sync_all()?;
    drop(file);
    std::fs::rename(&staged, path(root))
}

fn private_options() -> OpenOptions {
    let mut options = OpenOptions::new();
    options.write(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options
}

pub(crate) fn create_private_folder(path: &Path) -> Result<()> {
    let mut builder = std::fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder.create(path)
}
