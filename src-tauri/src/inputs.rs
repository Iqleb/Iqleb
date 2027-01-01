use std::collections::{HashMap, HashSet};
use std::ffi::{OsStr, OsString};
use std::fs::File;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex, MutexGuard};

use iqleb_core::{ClaimedFile, IqlebError, OutputFormat};

use crate::error::{internal_error, AppError, AppErrorKind};
use saving::Replaceable;

static RESERVED_OUTPUTS: LazyLock<Mutex<HashSet<PathBuf>>> =
    LazyLock::new(|| Mutex::new(HashSet::new()));

static PENDING_LOCKS: LazyLock<Mutex<HashMap<PathBuf, PendingLock>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

type Folders = HashMap<PathBuf, Option<String>>;

struct PendingLock(File);

impl Drop for PendingLock {
    fn drop(&mut self) {
        let _ = self.0.unlock();
    }
}

fn pending_lock(dir: &Path) -> std::io::Result<Option<PendingLock>> {
    Ok(iqleb_core::lock_pending(dir)?.map(PendingLock))
}

#[derive(Debug)]
pub(crate) struct ReservedOutput {
    path: PathBuf,
    key: PathBuf,
    marker: Option<ClaimedFile>,
    replaces: bool,
}

impl ReservedOutput {
    pub(crate) fn path(&self) -> &Path {
        &self.path
    }

    pub(crate) fn replaces(&self) -> bool {
        self.replaces
    }
}

impl Drop for ReservedOutput {
    fn drop(&mut self) {
        let mut taken = RESERVED_OUTPUTS.lock().unwrap_or_else(|e| e.into_inner());
        drop(self.marker.take());
        taken.remove(&self.key);
        if let Some(dir) = self.key.parent() {
            if !taken.iter().any(|key| key.parent() == Some(dir)) {
                PENDING_LOCKS
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .remove(dir);
            }
        }
    }
}

fn reservation_key(path: &Path) -> PathBuf {
    let path = iqleb_core::output_identity(path);
    if cfg!(any(windows, target_os = "macos")) {
        path.components()
            .fold(PathBuf::new(), |mut key, component| {
                let name = component.as_os_str();
                key.push(
                    name.to_str()
                        .map(|name| OsString::from(name.to_lowercase()))
                        .unwrap_or_else(|| name.to_ascii_lowercase()),
                );
                key
            })
    } else {
        path
    }
}

const OUT_OF_DESCRIPTORS: &[i32] = if cfg!(windows) { &[4] } else { &[23, 24] };
const DESCRIPTOR_RESERVE: u64 = 64;

fn reservation_error(path: &Path, error: std::io::Error) -> AppError {
    let error = match error.raw_os_error() {
        Some(code) if OUT_OF_DESCRIPTORS.contains(&code) => std::io::Error::other(format!(
            "the open-file limit is reached ({error}); raise it with `ulimit -n` or convert fewer files at once"
        )),
        _ => error,
    };
    AppError::new(
        AppErrorKind::OutputReservationFailed,
        format!(
            "Could not reserve an output beside '{}': {error}",
            path.display()
        ),
        [
            ("path", path.display().to_string()),
            ("detail", error.to_string()),
            ("detailTag", "foreign".into()),
        ],
    )
}

const FNV_OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0100_0000_01b3;

fn fnv_hash(text: &str) -> u64 {
    text.bytes().fold(FNV_OFFSET_BASIS, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(FNV_PRIME)
    })
}

fn marker_name(file_name: &OsStr) -> String {
    let key = reservation_key(Path::new(file_name));
    format!(".{:016x}.iqleb-reserve", fnv_hash(&key.to_string_lossy()))
}

const MAX_NAME_UNITS: usize = 255;

fn name_units(text: &str) -> usize {
    if cfg!(windows) {
        text.encode_utf16().count()
    } else {
        text.len()
    }
}

fn fit_stem(stem: &OsStr, tail: &str, salted: bool) -> OsString {
    let Some(text) = stem.to_str() else {
        return stem.to_os_string();
    };
    if name_units(text) + name_units(tail) <= MAX_NAME_UNITS {
        return stem.to_os_string();
    }
    let salt = if salted {
        format!("~{:08x}", fnv_hash(text) as u32)
    } else {
        String::new()
    };
    let budget = MAX_NAME_UNITS.saturating_sub(name_units(tail) + name_units(&salt));
    let mut used = 0;
    let kept = text
        .char_indices()
        .take_while(|(_, c)| {
            used += name_units(c.encode_utf8(&mut [0; 4]));
            used <= budget
        })
        .last()
        .map_or(0, |(i, c)| i + c.len_utf8());
    OsString::from(format!("{}{salt}", &text[..kept]))
}

fn occupied(path: &Path) -> Result<bool, AppError> {
    match std::fs::symlink_metadata(path) {
        Ok(_) => Ok(true),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(false),
        Err(error) if error.kind() == ErrorKind::InvalidFilename => Ok(false),
        Err(error) => Err(reservation_error(path, error)),
    }
}

fn is_lower_hex(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

fn is_iqleb_artifact(name: &str, len: u64) -> bool {
    let Some(stem) = name.strip_prefix('.') else {
        return false;
    };
    if let Some(hash) = stem.strip_suffix(".iqleb-reserve") {
        return len == 0 && hash.len() == 16 && is_lower_hex(hash);
    }
    stem.strip_suffix(".iqleb-tmp").is_some_and(|nonce| {
        let mut parts = nonce.split('-');
        let shaped = parts
            .by_ref()
            .take(3)
            .filter(|part| is_lower_hex(part))
            .count()
            == 3;
        shaped && parts.next().is_none()
    })
}

fn reclaim_abandoned(dir: &Path, taken: &HashSet<PathBuf>) {
    let dir_key = reservation_key(dir);
    let held: HashSet<String> = taken
        .iter()
        .filter(|key| key.parent() == Some(dir_key.as_path()))
        .filter_map(|key| key.file_name())
        .map(marker_name)
        .collect();
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if !held.contains(name.as_ref())
            && entry
                .metadata()
                .is_ok_and(|meta| meta.is_file() && is_iqleb_artifact(&name, meta.len()))
        {
            iqleb_core::remove_if_abandoned(&entry.path());
        }
    }
}

struct Found {
    path: PathBuf,
    key: PathBuf,
    marker: Option<ClaimedFile>,
    replaces: bool,
}

enum Claim<'a> {
    Reserve(&'a mut Folders),
    Plan(&'a mut HashSet<PathBuf>),
}

fn unique_from(
    base: PathBuf,
    to: OutputFormat,
    swept: &mut Folders,
    replaceable: &Replaceable,
) -> Result<ReservedOutput, AppError> {
    let found = find_name(base, to, replaceable, Claim::Reserve(swept))?;
    Ok(ReservedOutput {
        path: found.path,
        key: found.key,
        marker: found.marker,
        replaces: found.replaces,
    })
}

fn reserved_outputs() -> Result<MutexGuard<'static, HashSet<PathBuf>>, AppError> {
    RESERVED_OUTPUTS
        .lock()
        .map_err(|_| internal_error("the output reservation registry is unavailable"))
}

fn sweep_folder(dir: &Path) -> Result<(), AppError> {
    let taken = reserved_outputs()?;
    let was_pending = PENDING_LOCKS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .remove(&reservation_key(dir))
        .is_some();
    if let Some(_gate) = iqleb_core::SweepGate::enter(dir) {
        reclaim_abandoned(dir, &taken);
    }
    if was_pending {
        hold_pending(dir, pending_lock(dir).ok().flatten());
    }
    Ok(())
}

fn hold_pending(dir: &Path, gate: Option<PendingLock>) {
    if let Some(lock) = gate {
        PENDING_LOCKS
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .entry(reservation_key(dir))
            .or_insert(lock);
    }
}

fn find_name(
    base: PathBuf,
    to: OutputFormat,
    replaceable: &Replaceable,
    mut claim: Claim,
) -> Result<Found, AppError> {
    let dir = base
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let canonical_dir = std::fs::canonicalize(dir).map_err(|e| reservation_error(dir, e))?;
    let extension = format!(
        ".{}",
        base.extension()
            .and_then(|ext| ext.to_str())
            .unwrap_or_else(|| to.extension())
    );
    let base_stem = base.file_stem().unwrap_or_default();
    let stem = fit_stem(base_stem, &extension, true);
    let gate = match &mut claim {
        Claim::Reserve(folders) => {
            if !folders.contains_key(&canonical_dir) {
                sweep_folder(&canonical_dir)?;
                folders.insert(canonical_dir.clone(), None);
            }
            if let Some(refusal) = &folders[&canonical_dir] {
                let refusal = std::io::Error::other(refusal.clone());
                return Err(reservation_error(&base, refusal));
            }
            drop(reserved_outputs()?);
            match pending_lock(&canonical_dir) {
                Ok(gate) => gate,
                Err(error) => {
                    folders.insert(canonical_dir, Some(error.to_string()));
                    return Err(reservation_error(&base, error));
                }
            }
        }
        Claim::Plan(_) => None,
    };
    let mut taken = reserved_outputs()?;
    for n in 0..1000 {
        let candidate = if n == 0 && stem == base_stem {
            base.clone()
        } else {
            let tail = if n == 0 {
                extension.clone()
            } else {
                format!(" ({n}){extension}")
            };
            let mut name = fit_stem(&stem, &tail, false);
            name.push(tail);
            base.with_file_name(name)
        };
        let canonical = canonical_dir.join(candidate.file_name().unwrap_or_default());
        let key = reservation_key(&canonical);
        let replaces = n == 0 && replaceable.takes(&canonical, to);
        if taken.contains(&key) || (!replaces && occupied(&canonical)?) {
            continue;
        }
        let marker_path =
            canonical_dir.join(marker_name(candidate.file_name().unwrap_or_default()));
        let planned = match &mut claim {
            Claim::Reserve(_) => None,
            Claim::Plan(planned) => Some(planned),
        };
        if let Some(planned) = planned {
            if std::fs::symlink_metadata(&marker_path).is_ok() || !planned.insert(key.clone()) {
                continue;
            }
            return Ok(Found {
                path: candidate,
                key,
                marker: None,
                replaces,
            });
        }
        let marker = match ClaimedFile::reserve(&marker_path) {
            Ok(marker) => marker,
            Err(error)
                if error.kind() == ErrorKind::AlreadyExists
                    || std::fs::symlink_metadata(&marker_path).is_ok() =>
            {
                continue
            }
            Err(error) => return Err(reservation_error(&candidate, error)),
        };
        if !replaces && occupied(&canonical)? {
            continue;
        }
        hold_pending(&canonical_dir, gate);
        taken.insert(key.clone());
        return Ok(Found {
            path: candidate,
            key,
            marker: Some(marker),
            replaces,
        });
    }
    Err(AppError::new(
        AppErrorKind::OutputNameExhausted,
        format!("No free output name remains for '{}' (tried the base name and suffixes 1 through 999).", base.display()),
        [("path", base.display().to_string()), ("limit", "1000".into())],
    ))
}

#[cfg(target_os = "macos")]
fn soft_open_file_limit() -> Option<u64> {
    crate::open_files::soft_limit()
}

#[cfg(not(target_os = "macos"))]
fn soft_open_file_limit() -> Option<u64> {
    std::fs::read_to_string("/proc/self/limits")
        .ok()?
        .lines()
        .find_map(|line| line.strip_prefix("Max open files"))?
        .split_whitespace()
        .next()?
        .parse()
        .ok()
}

fn ensure_descriptor_headroom(first_input: &Path) -> Result<(), AppError> {
    let workers = std::thread::available_parallelism().map_or(1, |n| n.get() as u64);
    match soft_open_file_limit() {
        Some(limit) if limit < workers + DESCRIPTOR_RESERVE => Err(reservation_error(
            first_input,
            std::io::Error::other(format!(
                "the open-file limit is {limit}, below the {} Iqleb needs; raise it with `ulimit -n`; nothing was converted",
                workers + DESCRIPTOR_RESERVE
            )),
        )),
        _ => Ok(()),
    }
}

pub(crate) type Reservation = Result<ReservedOutput, AppError>;

fn isolate_reservation_failure(reservation: Reservation) -> Result<Reservation, AppError> {
    match reservation {
        Err(error) if error.kind != AppErrorKind::OutputReservationFailed.as_str() => Err(error),
        reservation => Ok(reservation),
    }
}

pub(crate) const MAX_FANOUT_FILES: usize = 2000;

fn non_unicode_name(path: &Path) -> AppError {
    AppError::new(
        AppErrorKind::NonUnicodeName,
        format!(
            "'{}' has a name that isn't valid Unicode, so its output couldn't be opened or \
             revealed from the app. Rename the file, then convert it again.",
            path.display()
        ),
        [("path", path.display().to_string())],
    )
}

pub(crate) fn is_skipped_in_folder(name: &std::ffi::OsStr) -> bool {
    let name = name.as_encoded_bytes();
    name.starts_with(b".")
        || name.starts_with(b"~$")
        || name.eq_ignore_ascii_case(b"Thumbs.db")
        || name.eq_ignore_ascii_case(b"desktop.ini")
}

pub(crate) fn input_key(path: &Path) -> PathBuf {
    let is_link = std::fs::symlink_metadata(path).is_ok_and(|meta| meta.is_symlink());
    if let (true, Some(name)) = (is_link, path.file_name()) {
        let parent = path.parent().filter(|p| !p.as_os_str().is_empty());
        if let Ok(directory) = std::fs::canonicalize(parent.unwrap_or(Path::new("."))) {
            return directory.join(name);
        }
    }
    std::fs::canonicalize(path)
        .or_else(|_| std::path::absolute(path))
        .unwrap_or_else(|_| path.to_path_buf())
}

pub(crate) fn ensure_regular_input(path: &Path) -> Result<(), IqlebError> {
    let Ok(metadata) = std::fs::metadata(path) else {
        return Ok(());
    };
    let kind = metadata.file_type();
    if kind.is_file() || kind.is_dir() {
        return Ok(());
    }
    Err(IqlebError::Io {
        path: path.display().to_string(),
        source: std::io::Error::new(
            ErrorKind::InvalidInput,
            format!(
                "{}, not a regular file; convert a regular file instead",
                special_kind(kind)
            ),
        ),
    })
}

pub(crate) fn is_bundle_dir(path: &Path) -> bool {
    path.is_dir()
        && iqleb_core::InputFormat::from_path(path)
            .is_ok_and(iqleb_core::InputFormat::is_bundle_directory)
}

pub(crate) fn bundle_dir_bytes(path: &Path) -> Option<u64> {
    let clean: std::path::PathBuf = path.components().collect();
    let root = std::fs::symlink_metadata(&clean).ok()?;
    if root.file_type().is_symlink() || !root.is_dir() {
        return Some(0);
    }
    let mut total = 0u64;
    for entry in std::fs::read_dir(&clean).ok()?.take(1_024) {
        let entry = entry.ok()?;
        let kind = entry.file_type().ok()?;
        if kind.is_file() {
            total = total.saturating_add(entry.metadata().ok()?.len());
        }
    }
    Some(total)
}

pub(crate) fn ensure_single_input(path: &Path) -> Result<(), AppError> {
    if path.is_dir() && !is_bundle_dir(path) {
        return Err(AppError::new(
            AppErrorKind::InputIsFolder,
            format!(
                "'{}' is a folder, not a file; choose the files inside it instead",
                path.display()
            ),
            [("path", path.display().to_string())],
        ));
    }
    ensure_regular_input(path).map_err(AppError::from)
}

#[cfg(unix)]
fn special_kind(kind: std::fs::FileType) -> &'static str {
    use std::os::unix::fs::FileTypeExt;
    if kind.is_fifo() {
        "it is a FIFO"
    } else if kind.is_socket() {
        "it is a socket"
    } else if kind.is_char_device() {
        "it is a character device"
    } else if kind.is_block_device() {
        "it is a block device"
    } else {
        "it is a special file"
    }
}

#[cfg(not(unix))]
fn special_kind(_: std::fs::FileType) -> &'static str {
    "it is a special file"
}

pub(crate) mod html_tables;
pub(crate) mod mirror;
pub(crate) mod saving;

#[cfg(test)]
mod keep_both;
#[cfg(test)]
pub(crate) use keep_both::{plan_file_outputs, plan_sheet_outputs, unique_output_path};

#[cfg(test)]
pub(crate) mod folder_tests;
#[cfg(test)]
mod reservation_tests;
#[cfg(all(test, unix))]
pub(crate) mod special_file_tests;
#[cfg(test)]
mod sweep_tests;
#[cfg(test)]
mod tests;
