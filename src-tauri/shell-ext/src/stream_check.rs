use std::fs::OpenOptions;
use std::io::Read;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Component, Path, PathBuf, Prefix};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Mutex, PoisonError};
use std::time::Duration;

use iqleb_formats::{transport_stream_layout, TRANSPORT_STREAM_PROBE_BYTES};
use windows::core::PCWSTR;
use windows::Win32::Storage::FileSystem::{
    FindClose, FindFirstFileW, GetDriveTypeW, FILE_ATTRIBUTE_DEVICE, FILE_ATTRIBUTE_DIRECTORY,
    FILE_ATTRIBUTE_OFFLINE, FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS, FILE_ATTRIBUTE_RECALL_ON_OPEN,
    FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_OPEN_NO_RECALL, WIN32_FIND_DATAW,
};

const MAX_FILES: usize = 8;
const TIME_LIMIT: Duration = Duration::from_millis(if cfg!(test) { 30_000 } else { 250 });
const DRIVE_REMOVABLE: u32 = 2;
const DRIVE_FIXED: u32 = 3;
const NAME_SURROGATE: u32 = 0x2000_0000;

static CHECKING: AtomicBool = AtomicBool::new(false);
static LAST: Mutex<Option<(Vec<PathBuf>, bool)>> = Mutex::new(None);

pub(crate) fn is_ambiguous(path: &Path) -> bool {
    path.extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("ts"))
}

pub(crate) fn check(files: Vec<PathBuf>) -> bool {
    let verdict = files.len() <= MAX_FILES && within(TIME_LIMIT, files.clone(), is_stream);
    *LAST.lock().unwrap_or_else(PoisonError::into_inner) = Some((files, verdict));
    verdict
}

pub(crate) fn passed(files: &[PathBuf]) -> bool {
    LAST.lock()
        .unwrap_or_else(PoisonError::into_inner)
        .as_ref()
        .is_some_and(|(checked, verdict)| *verdict && checked == files)
}

fn within(limit: Duration, files: Vec<PathBuf>, accepts: fn(&Path) -> bool) -> bool {
    if CHECKING.swap(true, Ordering::AcqRel) {
        return false;
    }
    let (send, receive) = mpsc::channel();
    let started = std::thread::Builder::new().spawn(move || {
        let verdict = files.iter().all(|file| accepts(file));
        CHECKING.store(false, Ordering::Release);
        let _ = send.send(verdict);
    });
    if started.is_err() {
        CHECKING.store(false, Ordering::Release);
    }
    receive.recv_timeout(limit).unwrap_or(false)
}

fn wide(text: &std::ffi::OsStr) -> Vec<u16> {
    text.encode_wide().chain(std::iter::once(0)).collect()
}

fn on_local_drive(path: &Path) -> bool {
    let Some(Component::Prefix(prefix)) = path.components().next() else {
        return false;
    };
    let Prefix::Disk(letter) = prefix.kind() else {
        return false;
    };
    let root = [u16::from(letter), u16::from(b':'), u16::from(b'\\'), 0];
    let kind = unsafe { GetDriveTypeW(PCWSTR(root.as_ptr())) };
    matches!(kind, DRIVE_REMOVABLE | DRIVE_FIXED)
}

fn is_plain_local_file(path: &Path) -> bool {
    if !path.is_absolute() {
        return false;
    }
    let mut current = PathBuf::new();
    for component in path.components() {
        current.push(component);
        match component {
            Component::Prefix(_) | Component::RootDir => continue,
            Component::Normal(_) => {}
            _ => return false,
        }
        if !is_local_entry(&current, current != path) {
            return false;
        }
    }
    true
}

fn is_local_entry(path: &Path, directory: bool) -> bool {
    let name = wide(path.as_os_str());
    let mut found = WIN32_FIND_DATAW::default();
    let Ok(search) = (unsafe { FindFirstFileW(PCWSTR(name.as_ptr()), &mut found) }) else {
        return false;
    };
    let _ = unsafe { FindClose(search) };
    let has = |flag: u32| found.dwFileAttributes & flag != 0;
    let elsewhere = FILE_ATTRIBUTE_DEVICE.0
        | FILE_ATTRIBUTE_OFFLINE.0
        | FILE_ATTRIBUTE_RECALL_ON_OPEN.0
        | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS.0;
    let link = has(FILE_ATTRIBUTE_REPARSE_POINT.0) && found.dwReserved0 & NAME_SURROGATE != 0;
    has(FILE_ATTRIBUTE_DIRECTORY.0) == directory && !has(elsewhere) && !link
}

fn is_stream(path: &Path) -> bool {
    if !on_local_drive(path) || !is_plain_local_file(path) {
        return false;
    }
    let mut head = Vec::with_capacity(TRANSPORT_STREAM_PROBE_BYTES);
    OpenOptions::new()
        .read(true)
        .custom_flags(FILE_FLAG_OPEN_NO_RECALL.0)
        .open(path)
        .and_then(|file| {
            file.take(TRANSPORT_STREAM_PROBE_BYTES as u64)
                .read_to_end(&mut head)
        })
        .is_ok_and(|_| transport_stream_layout(&head).is_some())
}

#[cfg(test)]
mod tests;
