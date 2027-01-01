use std::collections::HashSet;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use iqleb_core::{ClaimedFile, OnExisting, OutputFormat};
use tauri::Manager;

use super::mirror::{plan_mirrored, CreatedDirs, Planned};
use super::{
    ensure_descriptor_headroom, find_name, fnv_hash, isolate_reservation_failure,
    reservation_error, unique_from, Claim, Folders, Reservation, ReservedOutput, MAX_FANOUT_FILES,
};
use crate::error::{fanout_truncated, internal_error, AppError, AppErrorKind};
use crate::known_folders::KnownFolders;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
pub(crate) enum ExistingRule {
    #[default]
    Number,
    Replace,
}

#[derive(Debug, Clone, Default, serde::Deserialize)]
#[serde(rename_all = "camelCase", default)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts-export", ts(optional_fields))]
pub(crate) struct SavingArgs {
    folder: Option<String>,
    on_existing: Option<ExistingRule>,
    keep: Option<Vec<String>>,
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
pub(crate) struct PlannedOutput {
    pub(crate) path: String,
    pub(crate) replaces: bool,
    pub(crate) renamed: bool,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Saving {
    folder: Option<PathBuf>,
    replace: bool,
    keep: Vec<PathBuf>,
}

#[derive(Clone, Copy)]
pub(crate) struct Destination<'a> {
    pub(crate) path: &'a Path,
    pub(crate) on_existing: OnExisting,
}

impl<'a> From<&'a Path> for Destination<'a> {
    fn from(path: &'a Path) -> Self {
        Destination {
            path,
            on_existing: OnExisting::Preserve,
        }
    }
}

impl<'a> From<&'a PathBuf> for Destination<'a> {
    fn from(path: &'a PathBuf) -> Self {
        Destination::from(path.as_path())
    }
}

impl<'a> From<&'a ReservedOutput> for Destination<'a> {
    fn from(reserved: &'a ReservedOutput) -> Self {
        Destination {
            path: reserved.path(),
            on_existing: OnExisting::preserving(!reserved.replaces()),
        }
    }
}

type FileId = (u64, u64);

#[cfg(unix)]
fn file_id(path: &Path) -> Option<FileId> {
    use std::os::unix::fs::MetadataExt;
    let metadata = std::fs::metadata(path).ok()?;
    Some((metadata.dev(), metadata.ino()))
}

#[cfg(windows)]
fn file_id(path: &Path) -> Option<FileId> {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Storage::FileSystem::{
        GetFileInformationByHandle, BY_HANDLE_FILE_INFORMATION,
    };
    let file = std::fs::File::open(path).ok()?;
    let mut info = BY_HANDLE_FILE_INFORMATION {
        dwFileAttributes: 0,
        ftCreationTime: Default::default(),
        ftLastAccessTime: Default::default(),
        ftLastWriteTime: Default::default(),
        dwVolumeSerialNumber: 0,
        nFileSizeHigh: 0,
        nFileSizeLow: 0,
        nNumberOfLinks: 0,
        nFileIndexHigh: 0,
        nFileIndexLow: 0,
    };
    let read = unsafe { GetFileInformationByHandle(file.as_raw_handle() as _, &mut info) };
    (read != 0).then(|| {
        (
            u64::from(info.dwVolumeSerialNumber),
            (u64::from(info.nFileIndexHigh) << 32) | u64::from(info.nFileIndexLow),
        )
    })
}

#[cfg(not(any(unix, windows)))]
fn file_id(_: &Path) -> Option<FileId> {
    None
}

pub(super) struct Replaceable(Option<HashSet<FileId>>);

impl Replaceable {
    fn allows(&self, target: &Path) -> bool {
        let Some(inputs) = &self.0 else {
            return false;
        };
        std::fs::symlink_metadata(target).is_ok_and(|metadata| metadata.is_file())
            && file_id(target).is_some_and(|id| !inputs.contains(&id))
    }

    pub(super) fn takes(&self, target: &Path, to: OutputFormat) -> bool {
        let alone =
            to != OutputFormat::Obj || target.with_extension("mtl").symlink_metadata().is_err();
        alone && self.allows(target)
    }
}

static PROBES: AtomicU64 = AtomicU64::new(0);

fn folder_error(kind: AppErrorKind, folder: &Path, what: &str) -> AppError {
    AppError::new(
        kind,
        format!(
            "The folder '{}' {what}; nothing was converted.",
            folder.display()
        ),
        [("path", folder.display().to_string())],
    )
}

fn combined_base(first: &Path) -> PathBuf {
    let mut name = first.file_stem().unwrap_or_default().to_os_string();
    name.push("-combined.pdf");
    first.with_file_name(name)
}

impl SavingArgs {
    pub(crate) fn planned(self, known: &KnownFolders) -> Result<Saving, AppError> {
        let saving = Saving {
            folder: None,
            replace: self.on_existing == Some(ExistingRule::Replace),
            keep: self.keep.into_iter().flatten().map(PathBuf::from).collect(),
        };
        let Some(folder) = self.folder.map(PathBuf::from) else {
            return Ok(saving);
        };
        if !known.knows(&folder) {
            return Err(AppError::new(
                AppErrorKind::Forbidden,
                "that folder wasn't chosen in this app",
                [],
            ));
        }
        match std::fs::metadata(&folder) {
            Ok(metadata) if metadata.is_dir() => Ok(Saving {
                folder: Some(folder),
                ..saving
            }),
            Ok(_) => Err(folder_error(
                AppErrorKind::OutputFolderNotAFolder,
                &folder,
                "is a file, not a folder",
            )),
            Err(error) if error.kind() == ErrorKind::NotFound => Err(folder_error(
                AppErrorKind::OutputFolderMissing,
                &folder,
                "no longer exists",
            )),
            Err(error) => Err(reservation_error(&folder, error)),
        }
    }

    pub(crate) fn checked(self, known: &KnownFolders) -> Result<Saving, AppError> {
        let saving = self.planned(known)?;
        saving.ensure_writable()?;
        Ok(saving)
    }

    pub(crate) async fn checked_for(self, app: &tauri::AppHandle) -> Result<Saving, AppError> {
        let app = app.clone();
        tauri::async_runtime::spawn_blocking(move || self.checked(&app.state::<KnownFolders>()))
            .await
            .map_err(internal_error)?
    }
}

impl Saving {
    pub(crate) fn folder(&self) -> Option<&Path> {
        self.folder.as_deref()
    }

    fn ensure_writable(&self) -> Result<(), AppError> {
        let Some(folder) = &self.folder else {
            return Ok(());
        };
        let nonce = format!(
            "{}-{}",
            std::process::id(),
            PROBES.fetch_add(1, Ordering::Relaxed)
        );
        let probe = folder.join(format!(".{:016x}.iqleb-reserve", fnv_hash(&nonce)));
        match ClaimedFile::create(&probe) {
            Ok(_) => Ok(()),
            Err(error)
                if matches!(
                    error.kind(),
                    ErrorKind::PermissionDenied | ErrorKind::ReadOnlyFilesystem
                ) =>
            {
                Err(folder_error(
                    AppErrorKind::OutputFolderReadOnly,
                    folder,
                    "can't be written to",
                ))
            }
            Err(error) => Err(reservation_error(folder, error)),
        }
    }

    fn place(&self, beside: PathBuf) -> PathBuf {
        match (&self.folder, beside.file_name()) {
            (Some(folder), Some(name)) => folder.join(name),
            _ => beside,
        }
    }

    fn replaceable<'a>(&'a self, inputs: impl IntoIterator<Item = &'a PathBuf>) -> Replaceable {
        Replaceable(self.replace.then(|| {
            inputs
                .into_iter()
                .chain(&self.keep)
                .filter_map(|input| file_id(input))
                .collect()
        }))
    }

    pub(crate) fn single(&self, input: &Path, to: OutputFormat) -> Reservation {
        unique_from(
            self.place(iqleb_core::default_output_path(input, to)),
            to,
            &mut Folders::new(),
            &self.replaceable([&input.to_path_buf()]),
        )
    }

    pub(crate) fn combined(&self, inputs: &[PathBuf]) -> Reservation {
        let first = inputs
            .first()
            .ok_or_else(|| internal_error("a combined PDF needs at least one image"))?;
        unique_from(
            self.place(combined_base(first)),
            OutputFormat::Pdf,
            &mut Folders::new(),
            &self.replaceable(inputs),
        )
    }

    #[cfg(any(windows, test))]
    pub(crate) fn files(
        &self,
        inputs: Vec<PathBuf>,
        to: OutputFormat,
    ) -> Result<Vec<(PathBuf, Reservation)>, AppError> {
        if let Some(first) = inputs.first() {
            ensure_descriptor_headroom(first)?;
        }
        let replaceable = self.replaceable(&inputs);
        let mut swept = Folders::new();
        inputs
            .into_iter()
            .map(|input| {
                let base = self.place(iqleb_core::default_output_path(&input, to));
                let output =
                    isolate_reservation_failure(unique_from(base, to, &mut swept, &replaceable))?;
                Ok((input, output))
            })
            .collect()
    }

    pub(crate) fn targets(
        &self,
        items: Vec<(PathBuf, Result<OutputFormat, AppError>)>,
    ) -> Result<Vec<(PathBuf, Reservation)>, AppError> {
        if items.len() > MAX_FANOUT_FILES {
            let dir = items[0].0.parent().unwrap_or(Path::new(""));
            return Err(fanout_truncated(dir, items.len(), MAX_FANOUT_FILES));
        }
        if let Some((first, _)) = items.first() {
            ensure_descriptor_headroom(first)?;
        }
        let replaceable = self.replaceable(items.iter().map(|(input, _)| input));
        let mut swept = Folders::new();
        items
            .into_iter()
            .map(|(input, to)| {
                let output = match to {
                    Ok(to) => {
                        let base = self.place(iqleb_core::default_output_path(&input, to));
                        isolate_reservation_failure(unique_from(
                            base,
                            to,
                            &mut swept,
                            &replaceable,
                        ))?
                    }
                    Err(error) => Err(error),
                };
                Ok((input, output))
            })
            .collect()
    }

    pub(crate) fn kept_targets(
        &self,
        items: Vec<(PathBuf, Result<OutputFormat, AppError>)>,
        root: Option<&Path>,
    ) -> Result<Planned, AppError> {
        match (&self.folder, root) {
            (Some(folder), Some(root)) => {
                let replaceable = self.replaceable(items.iter().map(|(input, _)| input));
                plan_mirrored(items, root, folder, &replaceable)
            }
            _ => Ok((self.targets(items)?, CreatedDirs::default())),
        }
    }

    pub(crate) fn sheets(
        &self,
        input: &Path,
        sheets: &[String],
        to: OutputFormat,
    ) -> Result<Vec<(String, Reservation)>, AppError> {
        ensure_descriptor_headroom(input)?;
        let replaceable = self.replaceable([&input.to_path_buf()]);
        let mut swept = Folders::new();
        sheets
            .iter()
            .map(|name| {
                let base = self.place(iqleb_core::sheet_output_path(input, name, to));
                let output =
                    isolate_reservation_failure(unique_from(base, to, &mut swept, &replaceable))?;
                Ok((name.clone(), output))
            })
            .collect()
    }

    pub(crate) fn fanout(
        &self,
        input: &Path,
        labels: &[String],
        to: OutputFormat,
    ) -> Result<Vec<(usize, String, Reservation)>, AppError> {
        Ok(self
            .sheets(input, labels, to)?
            .into_iter()
            .enumerate()
            .map(|(index, (label, output))| (index, label, output))
            .collect())
    }

    fn plan(
        &self,
        bases: impl IntoIterator<Item = PathBuf>,
        to: OutputFormat,
        inputs: &[PathBuf],
    ) -> Result<Vec<PlannedOutput>, AppError> {
        let replaceable = self.replaceable(inputs);
        let mut planned = HashSet::new();
        bases
            .into_iter()
            .map(|beside| {
                let base = self.place(beside);
                let name = base.file_name().map(ToOwned::to_owned);
                let found = find_name(base, to, &replaceable, Claim::Plan(&mut planned))?;
                Ok(PlannedOutput {
                    renamed: found.path.file_name() != name.as_deref(),
                    path: found.path.display().to_string(),
                    replaces: found.replaces,
                })
            })
            .collect()
    }

    pub(crate) fn plan_files(
        &self,
        inputs: Vec<String>,
        to: OutputFormat,
    ) -> Result<Vec<PlannedOutput>, AppError> {
        let files: Vec<PathBuf> = inputs.into_iter().map(PathBuf::from).collect();
        let bases: Vec<PathBuf> = files
            .iter()
            .map(|input| iqleb_core::default_output_path(input, to))
            .collect();
        self.plan(bases, to, &files)
    }

    pub(crate) fn plan_sheets(
        &self,
        input: &Path,
        labels: &[String],
        to: OutputFormat,
    ) -> Result<Vec<PlannedOutput>, AppError> {
        let bases = labels
            .iter()
            .map(|label| iqleb_core::sheet_output_path(input, label, to));
        self.plan(bases, to, &[input.to_path_buf()])
    }

    pub(crate) fn plan_combined(&self, inputs: &[PathBuf]) -> Result<Vec<PlannedOutput>, AppError> {
        self.plan(
            inputs.first().map(|first| combined_base(first)),
            OutputFormat::Pdf,
            inputs,
        )
    }
}

#[cfg(test)]
mod tests;
