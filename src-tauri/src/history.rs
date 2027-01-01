use std::collections::BTreeMap;
use std::path::Path;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tauri::{Emitter, Manager};

use iqleb_core::{InputFormat, OutputFormat};

use crate::commands::batch::BatchFileOutcome;
use crate::commands::convert::ConvertOutcome;
use crate::error::{internal_error, system_error, AppError, AppErrorKind};
use crate::known_inputs::KnownInputs;
use crate::known_outputs::KnownOutputs;
use crate::publish::{CheckLevel, PUBLISHED_FIELD};
use crate::settings::{
    config_file, file_failed, lock_config_file, move_aside, retry_while_held, write_atomic, HELD,
};

pub(crate) const MIXED_TARGET: &str = "mixed";
pub(crate) const HISTORY_CAP: usize = 500;
pub(crate) const HISTORY_PATHS_CAP: usize = 50;
const HISTORY_BYTES_CAP: u64 = 64 * 1024 * 1024;
const SCHEMA_VERSION: u64 = 1;
const NOT_STARTED: [&str; 3] = [
    "conversion-running",
    "operation-in-progress",
    "invalid-operation",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
pub(crate) enum HistoryStatus {
    Done,
    Failed,
    Stopped,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
pub(crate) struct HistoryError {
    pub(crate) kind: String,
    pub(crate) message: String,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    #[cfg_attr(
        feature = "ts-export",
        ts(as = "Option<BTreeMap<String, String>>", optional)
    )]
    pub(crate) fields: BTreeMap<String, String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
pub(crate) struct HistoryEntry {
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) inputs: Vec<String>,
    pub(crate) input_count: usize,
    pub(crate) outputs: Vec<String>,
    pub(crate) output_count: usize,
    #[serde(default)]
    pub(crate) failed_count: usize,
    pub(crate) from: String,
    pub(crate) to: String,
    pub(crate) status: HistoryStatus,
    pub(crate) started_at: u64,
    pub(crate) finished_at: u64,
    pub(crate) duration_ms: u64,
    #[serde(default)]
    pub(crate) input_bytes: Option<u64>,
    #[serde(default)]
    pub(crate) output_bytes: Option<u64>,
    #[serde(default)]
    pub(crate) error: Option<HistoryError>,
    #[serde(default)]
    pub(crate) options: BTreeMap<String, String>,
    #[serde(default)]
    pub(crate) verification: Option<CheckLevel>,
}

pub(crate) fn codec_option(to: OutputFormat, codec: &str) -> Option<(&'static str, String)> {
    (to == OutputFormat::Parquet).then(|| ("codec", codec.to_owned()))
}

pub(crate) struct Run {
    id: String,
    inputs: Vec<String>,
    named_after: Option<String>,
    to: String,
    options: BTreeMap<String, String>,
    started_at: SystemTime,
    clock: Instant,
}

fn epoch_ms(time: SystemTime) -> u64 {
    time.duration_since(UNIX_EPOCH)
        .map(|since| since.as_millis() as u64)
        .unwrap_or_default()
}

fn outcome_status(error: &AppError) -> HistoryStatus {
    if error.kind == "cancelled" {
        HistoryStatus::Stopped
    } else {
        HistoryStatus::Failed
    }
}

fn sum(parts: impl Iterator<Item = Option<u64>>) -> Option<u64> {
    parts.flatten().reduce(|total, part| total + part)
}

fn stored_outputs(mut outputs: Vec<String>) -> Vec<String> {
    if outputs.len() > HISTORY_PATHS_CAP {
        outputs.drain(HISTORY_PATHS_CAP - 1..outputs.len() - 1);
    }
    outputs
}

impl Run {
    pub(crate) fn start(
        id: &str,
        inputs: &[String],
        to: &str,
        options: impl IntoIterator<Item = (&'static str, String)>,
    ) -> Self {
        Run {
            id: id.to_owned(),
            inputs: inputs.to_vec(),
            named_after: None,
            to: to.to_lowercase(),
            options: options
                .into_iter()
                .map(|(name, value)| (name.to_owned(), value))
                .collect(),
            started_at: SystemTime::now(),
            clock: Instant::now(),
        }
    }

    pub(crate) fn named_after(self, path: Option<String>) -> Self {
        Run {
            named_after: path,
            ..self
        }
    }

    fn entry(
        self,
        status: HistoryStatus,
        input_count: usize,
        outputs: Vec<String>,
        bytes: (Option<u64>, Option<u64>),
        verification: Option<CheckLevel>,
        error: Option<&AppError>,
    ) -> HistoryEntry {
        let first = self.inputs.first().map(Path::new);
        let named = self.named_after.as_deref().map(Path::new).or(first);
        HistoryEntry {
            id: self.id,
            name: named
                .map(|path| path.file_name().unwrap_or(path.as_os_str()))
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default(),
            from: first
                .and_then(|path| InputFormat::from_path(path).ok())
                .map(|format| format!("{format:?}").to_lowercase())
                .unwrap_or_default(),
            input_count,
            inputs: self.inputs.into_iter().take(HISTORY_PATHS_CAP).collect(),
            output_count: outputs.len(),
            failed_count: 0,
            outputs: stored_outputs(outputs),
            to: self.to,
            status,
            started_at: epoch_ms(self.started_at),
            finished_at: epoch_ms(SystemTime::now()),
            duration_ms: self.clock.elapsed().as_millis() as u64,
            input_bytes: bytes.0,
            output_bytes: bytes.1,
            error: error.map(|error| HistoryError {
                kind: error.kind.clone(),
                message: error.message.clone(),
                fields: error.fields.clone(),
            }),
            options: self.options,
            verification,
        }
    }

    fn refused(self, error: &AppError) -> Option<HistoryEntry> {
        if NOT_STARTED.contains(&error.kind.as_str()) {
            return None;
        }
        let count = self.inputs.len();
        Some(
            self.entry(
                outcome_status(error),
                count,
                error
                    .fields
                    .get(PUBLISHED_FIELD)
                    .cloned()
                    .into_iter()
                    .collect(),
                (None, None),
                None,
                Some(error),
            ),
        )
    }

    pub(crate) fn finished_one(
        self,
        result: &Result<ConvertOutcome, AppError>,
    ) -> Option<HistoryEntry> {
        match result {
            Ok(outcome) => {
                let count = self.inputs.len();
                Some(self.entry(
                    HistoryStatus::Done,
                    count,
                    vec![outcome.output_path.clone()],
                    (Some(outcome.input_bytes), Some(outcome.output_bytes)),
                    outcome.verification,
                    None,
                ))
            }
            Err(error) => self.refused(error),
        }
    }

    pub(crate) fn finished_many(
        self,
        result: &Result<Vec<BatchFileOutcome>, AppError>,
    ) -> Option<HistoryEntry> {
        let outcomes = match result {
            Ok(outcomes) => outcomes,
            Err(error) => return self.refused(error),
        };
        let failure = |cancelled: bool| {
            outcomes
                .iter()
                .filter(|outcome| outcome.is_failure())
                .filter_map(|outcome| outcome.error.as_ref())
                .find(|error| (error.kind == "cancelled") == cancelled)
        };
        let error = failure(true).or_else(|| failure(false));
        let done = || outcomes.iter().filter(|outcome| outcome.ok);
        let mut levels = done().map(|outcome| outcome.verification);
        let shared = levels
            .next()
            .flatten()
            .filter(|level| levels.all(|other| other == Some(*level)));
        Some(HistoryEntry {
            failed_count: outcomes
                .iter()
                .filter(|outcome| outcome.is_failure())
                .filter(|outcome| {
                    outcome
                        .error
                        .as_ref()
                        .is_none_or(|error| error.kind != "cancelled")
                })
                .count(),
            ..self.entry(
                error.map_or(HistoryStatus::Done, outcome_status),
                outcomes
                    .iter()
                    .filter(|outcome| outcome.ok || outcome.is_failure())
                    .count(),
                done()
                    .filter_map(|outcome| outcome.output_path.clone())
                    .chain(outcomes.iter().filter_map(|outcome| {
                        outcome.error.as_ref()?.fields.get(PUBLISHED_FIELD).cloned()
                    }))
                    .collect(),
                (
                    sum(done().map(|outcome| outcome.input_bytes)),
                    sum(done().map(|outcome| outcome.output_bytes)),
                ),
                shared,
                error,
            )
        })
    }
}

struct Stored {
    entries: Vec<HistoryEntry>,
    newer: bool,
}

fn parse(bytes: &[u8]) -> Option<Stored> {
    let Value::Object(mut file) = serde_json::from_slice(bytes).ok()? else {
        return None;
    };
    let newer = !matches!(
        file.get("schemaVersion")?.as_u64(),
        Some(version) if version <= SCHEMA_VERSION
    );
    let entries = match file.remove("entries") {
        Some(Value::Array(entries)) => entries,
        _ if newer => Vec::new(),
        _ => return None,
    };
    Some(Stored {
        entries: entries
            .into_iter()
            .filter_map(|entry| serde_json::from_value::<HistoryEntry>(entry).ok())
            .take(HISTORY_CAP)
            .map(|mut entry| {
                entry.inputs.truncate(HISTORY_PATHS_CAP);
                entry.outputs.truncate(HISTORY_PATHS_CAP);
                entry
            })
            .collect(),
        newer,
    })
}

fn read_checked(path: &Path) -> Result<(Stored, bool), AppError> {
    let empty = Stored {
        entries: Vec::new(),
        newer: false,
    };
    let oversized = std::fs::metadata(path).is_ok_and(|file| file.len() > HISTORY_BYTES_CAP);
    let stored = if oversized {
        None
    } else {
        match retry_while_held(HELD, || std::fs::read(path)) {
            Ok(bytes) if bytes.is_empty() => return Ok((empty, false)),
            Ok(bytes) => parse(&bytes),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Ok((empty, false))
            }
            Err(error) => return Err(file_failed(path)(error)),
        }
    };
    match stored {
        Some(stored) => Ok((stored, false)),
        None => move_aside(path).map(|_| (empty, true)),
    }
}

fn read(path: &Path) -> Result<Stored, AppError> {
    read_checked(path).map(|(stored, _)| stored)
}

fn write_unlocked(path: &Path, entries: &[HistoryEntry]) -> Result<(), AppError> {
    let file = serde_json::json!({ "schemaVersion": SCHEMA_VERSION, "entries": entries });
    write_atomic(
        path,
        &serde_json::to_vec_pretty(&file).map_err(internal_error)?,
    )
}

pub(crate) fn try_load(path: &Path) -> Result<Vec<HistoryEntry>, AppError> {
    let _guard = lock_config_file(path)?;
    let (stored, moved) = read_checked(path)?;
    if moved {
        return Err(system_error(
            AppErrorKind::AppFileFailed,
            path,
            "history.json was unreadable and moved aside",
        ));
    }
    Ok(stored.entries)
}

#[cfg(test)]
pub(crate) fn load(path: &Path) -> Vec<HistoryEntry> {
    try_load(path).unwrap_or_default()
}

pub(crate) fn append(path: &Path, entry: HistoryEntry) -> Result<bool, AppError> {
    let _guard = lock_config_file(path)?;
    let stored = read(path)?;
    if stored.newer {
        return Ok(false);
    }
    let mut entries = stored.entries;
    entries.insert(0, entry);
    entries.truncate(HISTORY_CAP);
    write_unlocked(path, &entries).map(|()| true)
}

pub(crate) fn clear(path: &Path) -> Result<bool, AppError> {
    let _guard = lock_config_file(path)?;
    if read(path)?.newer {
        return Ok(false);
    }
    write_unlocked(path, &[]).map(|()| true)
}

pub(crate) fn remove(path: &Path, ids: &[String]) -> Result<bool, AppError> {
    let _guard = lock_config_file(path)?;
    let stored = read(path)?;
    if stored.newer {
        return Ok(false);
    }
    let mut entries = stored.entries;
    let before = entries.len();
    entries.retain(|entry| !ids.contains(&entry.id));
    if entries.len() == before {
        return Ok(true);
    }
    write_unlocked(path, &entries).map(|()| true)
}

pub(crate) fn remove_and_notify(
    path: &Path,
    ids: &[String],
    changed: impl FnOnce(),
) -> Result<bool, AppError> {
    let removed = remove(path, ids);
    changed();
    removed
}

pub(crate) fn admit(
    mut entries: Vec<HistoryEntry>,
    inputs: &KnownInputs,
    outputs: &KnownOutputs,
) -> Vec<HistoryEntry> {
    for entry in &mut entries {
        entry.inputs.retain(|input| inputs.record(Path::new(input)));
        for output in &entry.outputs {
            if !Path::new(output).is_dir() {
                outputs.record(output.into());
            }
        }
    }
    entries
}

fn history_path(app: &tauri::AppHandle) -> Result<std::path::PathBuf, AppError> {
    config_file(app, "history.json")
}

pub(crate) async fn record(app: &tauri::AppHandle, entry: Option<HistoryEntry>) {
    let Some(entry) = entry else {
        return;
    };
    let app = app.clone();
    let _ = tauri::async_runtime::spawn_blocking(move || {
        match history_path(&app).and_then(|path| append(&path, entry)) {
            Ok(true) => {
                let _ = app.emit("history-changed", ());
            }
            Ok(false) => {}
            Err(error) => eprintln!("iqleb: history.json was not updated: {}", error.message),
        }
    })
    .await;
}

#[tauri::command]
pub(crate) async fn load_history(app: tauri::AppHandle) -> Result<Vec<HistoryEntry>, AppError> {
    let path = history_path(&app)?;
    tauri::async_runtime::spawn_blocking(move || {
        let entries = try_load(&path)?;
        Ok(admit(
            entries,
            &app.state::<KnownInputs>(),
            &app.state::<KnownOutputs>(),
        ))
    })
    .await
    .map_err(internal_error)?
}

#[tauri::command]
pub(crate) async fn clear_history(app: tauri::AppHandle) -> Result<bool, AppError> {
    let path = history_path(&app)?;
    let cleared = tauri::async_runtime::spawn_blocking(move || clear(&path))
        .await
        .map_err(internal_error)??;
    let _ = app.emit("history-changed", ());
    Ok(cleared)
}

#[tauri::command]
pub(crate) async fn remove_history_entries(
    app: tauri::AppHandle,
    ids: Vec<String>,
) -> Result<bool, AppError> {
    let path = history_path(&app)?;
    tauri::async_runtime::spawn_blocking(move || {
        remove_and_notify(&path, &ids, || {
            let _ = app.emit("history-changed", ());
        })
    })
    .await
    .map_err(internal_error)?
}

#[cfg(test)]
mod tests;
