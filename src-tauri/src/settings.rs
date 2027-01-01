use std::collections::{BTreeMap, VecDeque};
use std::fs::{File, OpenOptions, TryLockError};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant, SystemTime};

use serde_json::{Map, Value};
use tauri::Manager;

use crate::error::{internal_error, system_error, AppError, AppErrorKind};
use crate::known_folders::KnownFolders;

pub(crate) fn app_context() -> tauri::Context<tauri::Wry> {
    let mut context = tauri::generate_context!();
    if cfg!(debug_assertions) {
        context.config_mut().identifier.push_str(".dev");
    }
    context
}

const LOCK_WAIT: Duration = Duration::from_secs(5);
const LOCK_RETRY: Duration = Duration::from_millis(2);
const HELD_WAIT: Duration = Duration::from_secs(1);
pub(crate) const HELD: &[i32] = &[32, 33];
const HELD_TARGET: &[i32] = &[5, 32, 33];
const CORRUPT_COPIES: usize = 8;
pub(crate) const SETTINGS_KEPT_ASIDE_FIELD: &str = "settingsKeptAside";
pub(crate) const CONFIG_DIR_ENV: &str = "IQLEB_CONFIG_DIR";

#[cfg(any(test, feature = "ts-export"))]
pub(crate) struct IslandWidth {
    pub(crate) field: &'static str,
    pub(crate) min: u32,
    pub(crate) max: u32,
    pub(crate) default: u32,
}

#[cfg(any(test, feature = "ts-export"))]
pub(crate) const LIST_WIDTH: IslandWidth = IslandWidth {
    field: "listWidth",
    min: 160,
    max: 440,
    default: 240,
};

#[cfg(any(test, feature = "ts-export"))]
pub(crate) const PANEL_WIDTH: IslandWidth = IslandWidth {
    field: "panelWidth",
    min: 280,
    max: 600,
    default: 380,
};

static KEPT_ASIDE: Mutex<BTreeMap<PathBuf, PathBuf>> = Mutex::new(BTreeMap::new());

fn take_kept_aside(path: &Path) -> Option<PathBuf> {
    KEPT_ASIDE
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .remove(path)
}

pub(crate) fn merge_settings(mut base: Map<String, Value>, patch: Value) -> Map<String, Value> {
    if let Value::Object(patch) = patch {
        for (key, value) in patch {
            base.insert(key, value);
        }
    }
    base
}

fn config_dir_override(value: Option<std::ffi::OsString>) -> Option<PathBuf> {
    value
        .map(PathBuf::from)
        .filter(|dir| dir.is_absolute() && dir.is_dir())
}

pub(crate) fn config_file(app: &tauri::AppHandle, name: &str) -> Result<PathBuf, AppError> {
    let dir = match config_dir_override(std::env::var_os(CONFIG_DIR_ENV)) {
        Some(dir) => dir,
        None => app.path().app_config_dir().map_err(internal_error)?,
    };
    Ok(dir.join(name))
}

fn settings_path(app: &tauri::AppHandle) -> Result<PathBuf, AppError> {
    config_file(app, "settings.json")
}

pub(crate) fn read_settings(app: &tauri::AppHandle) -> Map<String, Value> {
    settings_path(app)
        .map(|path| read_settings_file(&path))
        .unwrap_or_default()
}

fn sibling(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(suffix);
    path.with_file_name(name)
}

static LOCK_QUEUES: Mutex<BTreeMap<PathBuf, VecDeque<u64>>> = Mutex::new(BTreeMap::new());
static QUEUE_CHANGED: Condvar = Condvar::new();
static NEXT_TICKET: AtomicU64 = AtomicU64::new(0);

fn lock_queues() -> MutexGuard<'static, BTreeMap<PathBuf, VecDeque<u64>>> {
    LOCK_QUEUES.lock().unwrap_or_else(PoisonError::into_inner)
}

struct QueuePlace {
    path: PathBuf,
    ticket: u64,
}

impl QueuePlace {
    fn join(path: &Path) -> Self {
        let ticket = NEXT_TICKET.fetch_add(1, Ordering::Relaxed);
        lock_queues()
            .entry(path.to_path_buf())
            .or_default()
            .push_back(ticket);
        Self {
            path: path.to_path_buf(),
            ticket,
        }
    }

    fn wait_for_turn(&self, deadline: Instant) -> bool {
        let mut queues = lock_queues();
        while queues[&self.path].front() != Some(&self.ticket) {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return false;
            }
            queues = QUEUE_CHANGED
                .wait_timeout(queues, left)
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
        true
    }
}

impl Drop for QueuePlace {
    fn drop(&mut self) {
        let mut queues = lock_queues();
        if let Some(queue) = queues.get_mut(&self.path) {
            queue.retain(|ticket| *ticket != self.ticket);
            if queue.is_empty() {
                queues.remove(&self.path);
            }
        }
        QUEUE_CHANGED.notify_all();
    }
}

pub(crate) struct SettingsLock {
    _file: File,
    _place: QueuePlace,
}

fn locked_by_another_window(path: &Path) -> AppError {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    AppError::new(
        AppErrorKind::AppFileLocked,
        format!("{name} is locked by another Iqleb window"),
        [("file", name.into_owned())],
    )
}

pub(crate) fn file_failed(path: &Path) -> impl Fn(std::io::Error) -> AppError + '_ {
    move |reason| system_error(AppErrorKind::AppFileFailed, path, reason)
}

pub(crate) fn lock_config_file(path: &Path) -> Result<SettingsLock, AppError> {
    lock_settings(path, LOCK_WAIT)
}

fn lock_settings(path: &Path, wait: Duration) -> Result<SettingsLock, AppError> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(file_failed(path))?;
    }
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(sibling(path, ".lock"))
        .map_err(file_failed(path))?;
    let deadline = Instant::now() + wait;
    let place = QueuePlace::join(path);
    if !place.wait_for_turn(deadline) {
        return Err(locked_by_another_window(path));
    }
    loop {
        match file.try_lock() {
            Ok(()) => {
                return Ok(SettingsLock {
                    _file: file,
                    _place: place,
                })
            }
            Err(TryLockError::WouldBlock) if Instant::now() < deadline => {
                std::thread::sleep(LOCK_RETRY)
            }
            Err(TryLockError::WouldBlock) => return Err(locked_by_another_window(path)),
            Err(TryLockError::Error(reason)) => return Err(file_failed(path)(reason)),
        }
    }
}

fn read_settings_file(path: &Path) -> Map<String, Value> {
    try_read_settings_file(path).unwrap_or_default()
}

fn try_read_settings_file(path: &Path) -> Option<Map<String, Value>> {
    match lock_settings(path, LOCK_WAIT) {
        Ok(_guard) => load_unlocked(path).ok(),
        Err(_) => read_unlocked(path),
    }
}

pub(crate) fn retry_while_held<T>(
    codes: &[i32],
    act: impl Fn() -> std::io::Result<T>,
) -> std::io::Result<T> {
    let held = |error: &std::io::Error| {
        cfg!(windows)
            && error
                .raw_os_error()
                .is_some_and(|code| codes.contains(&code))
    };
    let deadline = Instant::now() + HELD_WAIT;
    loop {
        match act() {
            Err(error) if held(&error) && Instant::now() < deadline => {
                std::thread::sleep(LOCK_RETRY)
            }
            result => return result,
        }
    }
}

fn read_unlocked(path: &Path) -> Option<Map<String, Value>> {
    match retry_while_held(HELD, || std::fs::read(path)) {
        Ok(bytes) if bytes.is_empty() => Some(Map::new()),
        Ok(bytes) => match serde_json::from_slice::<Value>(&bytes) {
            Ok(Value::Object(map)) => Some(map),
            _ => None,
        },
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Some(Map::new()),
        Err(_) => None,
    }
}

fn load_unlocked(path: &Path) -> Result<Map<String, Value>, AppError> {
    match read_unlocked(path) {
        Some(map) => Ok(map),
        None => keep_damaged(path).map(|()| Map::new()),
    }
}

fn keep_damaged(path: &Path) -> Result<(), AppError> {
    let target = move_aside(path)?;
    KEPT_ASIDE
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .insert(path.to_path_buf(), target);
    Ok(())
}

pub(crate) fn move_aside(path: &Path) -> Result<PathBuf, AppError> {
    let slots: Vec<PathBuf> = (0..CORRUPT_COPIES)
        .map(|slot| match slot {
            0 => sibling(path, ".corrupt"),
            slot => sibling(path, &format!(".corrupt.{slot}")),
        })
        .collect();
    let modified = |slot: &&PathBuf| {
        std::fs::metadata(slot)
            .and_then(|meta| meta.modified())
            .unwrap_or(SystemTime::UNIX_EPOCH)
    };
    let target = slots
        .iter()
        .find(|slot| !slot.exists())
        .or_else(|| slots.iter().min_by_key(modified))
        .expect("at least one slot");
    retry_while_held(HELD, || std::fs::rename(path, target)).map_err(file_failed(path))?;
    eprintln!(
        "iqleb: {} could not be read; kept as {} and started from defaults",
        path.display(),
        target.display()
    );
    Ok(target.clone())
}

fn remove_stale_staging(path: &Path) {
    let (Some(dir), Some(name)) = (path.parent(), path.file_name().and_then(|n| n.to_str())) else {
        return;
    };
    let prefix = format!("{name}.");
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let file_name = entry.file_name();
        let is_staging = file_name
            .to_str()
            .and_then(|n| n.strip_prefix(&prefix))
            .and_then(|n| n.strip_suffix(".tmp"))
            .is_some_and(|pid| !pid.is_empty() && pid.bytes().all(|b| b.is_ascii_digit()));
        if is_staging {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

pub(crate) fn update_settings(app: &tauri::AppHandle, patch: Value) -> Result<(), AppError> {
    update_settings_file(&settings_path(app)?, patch)
}

fn update_settings_file(path: &Path, patch: Value) -> Result<(), AppError> {
    let _guard = lock_settings(path, LOCK_WAIT)?;
    let merged = merge_settings(load_unlocked(path)?, patch);
    write_unlocked(path, &merged)
}

fn write_unlocked(path: &Path, settings: &Map<String, Value>) -> Result<(), AppError> {
    let json =
        serde_json::to_vec_pretty(&Value::Object(settings.clone())).map_err(internal_error)?;
    write_atomic(path, &json)
}

pub(crate) fn write_atomic(path: &Path, json: &[u8]) -> Result<(), AppError> {
    remove_stale_staging(path);
    let temp = sibling(path, &format!(".{}.tmp", std::process::id()));
    let result = (|| {
        let mut file = File::create(&temp)?;
        file.write_all(json)?;
        file.sync_all()?;
        retry_while_held(HELD_TARGET, || std::fs::rename(&temp, path))
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&temp);
    }
    result.map_err(file_failed(path))
}

#[tauri::command]
pub(crate) fn load_settings(app: tauri::AppHandle) -> Value {
    let Some(settings) = settings_path(&app)
        .ok()
        .and_then(|path| loaded_settings(&path))
    else {
        return Value::Null;
    };
    app.state::<KnownFolders>().record_stored(&settings);
    Value::Object(settings)
}

fn loaded_settings(path: &Path) -> Option<Map<String, Value>> {
    let mut settings = try_read_settings_file(path)?;
    settings.remove(SETTINGS_KEPT_ASIDE_FIELD);
    if let Some(kept) = take_kept_aside(path) {
        settings.insert(
            SETTINGS_KEPT_ASIDE_FIELD.into(),
            Value::String(kept.to_string_lossy().into_owned()),
        );
    }
    Some(settings)
}

#[tauri::command]
pub(crate) fn save_settings(app: tauri::AppHandle, mut patch: Value) -> Result<(), AppError> {
    app.state::<KnownFolders>().keep_known(&mut patch);
    update_settings(&app, patch)
}

#[cfg(test)]
mod config_dir_tests;
#[cfg(test)]
mod failure_tests;
#[cfg(all(test, windows))]
mod held_file_tests;
#[cfg(test)]
mod island_width_tests;
#[cfg(test)]
mod kept_aside_tests;
#[cfg(test)]
mod lock_tests;
#[cfg(test)]
mod recovery_tests;
#[cfg(test)]
mod staging_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod unread_tests;
