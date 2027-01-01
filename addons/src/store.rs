use std::collections::BTreeMap;
use std::ffi::{OsStr, OsString};
use std::fmt;
use std::io::ErrorKind;
use std::path::{Component, Path, PathBuf};

use iqleb_formats::{hex, AddonRoute, Sha256};

use crate::files::{hash_plain, plain_folder, read_plain};
use crate::lock_file::{self, Pinned, State};
use crate::manifest::is_id;
use crate::{clean, Manifest, ManifestError, MAX_MANIFEST_BYTES};

const MAX_FILES_BYTES: u64 = 536_870_912;
const MAX_FOLDERS: usize = 1_000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StoreError {
    Off,
    NoFolder,
    Io { path: PathBuf, reason: String },
    NotRemoved { path: PathBuf, reason: String },
    NotFound(String),
    NotUsable { id: String, reason: String },
    NotEnabled(String),
    ChangedSinceShown(String),
    Program(String),
    NoSuchRoute { id: String, route: String },
}

impl StoreError {
    pub(crate) fn io(path: &Path, error: &std::io::Error) -> Self {
        StoreError::Io {
            path: path.to_path_buf(),
            reason: clean(&error.to_string()),
        }
    }
}

impl fmt::Display for StoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            StoreError::Off => {
                f.write_str("Add-ons are off. Turn them on first ('iqleb addons on' on the command line).")
            }
            StoreError::NoFolder => {
                f.write_str("This account has no home folder, so there is no add-ons folder.")
            }
            StoreError::Io { path, reason } => write!(
                f,
                "Could not use '{}': {reason}.",
                path.display()
            ),
            StoreError::NotRemoved { path, reason } => write!(
                f,
                "The add-on is disabled, but its folder could not be deleted: {reason}. Delete '{}' yourself.",
                path.display()
            ),
            StoreError::NotFound(id) => write!(f, "There is no add-on '{}'.", clean(id)),
            StoreError::NotUsable { id, reason } => {
                write!(f, "The add-on '{}' cannot be used: {reason}.", clean(id))
            }
            StoreError::NotEnabled(id) => write!(f, "The add-on '{}' is not enabled.", clean(id)),
            StoreError::ChangedSinceShown(id) => write!(
                f,
                "The add-on '{id}' changed after it was shown. Nothing was enabled; look at it again."
            ),
            StoreError::Program(reason) => f.write_str(reason),
            StoreError::NoSuchRoute { id, route } => {
                write!(f, "The add-on '{id}' does not convert {}.", clean(route))
            }
        }
    }
}

impl std::error::Error for StoreError {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    Missing,
    Disabled(String),
    Changed(String),
    Incompatible(String),
    Several(Vec<String>),
    Store(StoreError),
}

impl From<StoreError> for Refusal {
    fn from(error: StoreError) -> Self {
        match error {
            StoreError::Off => Refusal::Missing,
            other => Refusal::Store(other),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Status {
    Detected,
    Enabled,
    Changed,
    NotForThisComputer,
    NeedsNewerIqleb,
    NeedsNewerAddon,
    Invalid(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sheet {
    pub folder: String,
    pub status: Status,
    pub manifest: Option<Manifest>,
    pub fingerprint: Option<String>,
    pub program: Option<PathBuf>,
    pub preferred: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Enabled {
    pub folder: PathBuf,
    pub manifest: Manifest,
    pub executable: PathBuf,
    pub fingerprint: String,
    pub program: Option<PathBuf>,
}

impl Enabled {
    pub fn listed_files(&self) -> Vec<PathBuf> {
        let names = self.manifest.files.keys();
        names.map(|name| self.folder.join(name)).collect()
    }
}

pub fn default_root() -> Option<PathBuf> {
    let folder = |name: &str| {
        std::env::var_os(name)
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
    };
    if cfg!(windows) {
        Some(folder("LOCALAPPDATA")?.join("Iqleb"))
    } else if cfg!(target_os = "macos") {
        Some(folder("HOME")?.join("Library/Application Support/Iqleb"))
    } else {
        let data = folder("XDG_DATA_HOME").or_else(|| Some(folder("HOME")?.join(".local/share")));
        Some(data?.join("iqleb"))
    }
}

struct Loaded {
    manifest: Manifest,
    hash: String,
}

pub struct Store {
    root: PathBuf,
}

impl Store {
    pub fn at(root: PathBuf) -> Self {
        Store { root }
    }

    pub fn open_default() -> Result<Self, StoreError> {
        default_root().map(Store::at).ok_or(StoreError::NoFolder)
    }

    pub fn folder(&self) -> PathBuf {
        self.root.join("addons")
    }

    pub fn is_on(&self) -> Result<bool, StoreError> {
        Ok(self.state()?.on)
    }

    pub fn is_out_of_reach(&self) -> bool {
        lock_file::is_out_of_reach(&self.root)
    }

    pub fn set_on(&self, on: bool) -> Result<(), StoreError> {
        lock_file::update(&self.root, |state| {
            state.on = on;
            Ok(())
        })?;
        if on {
            lock_file::create_private_folder(&self.folder())
                .map_err(|error| StoreError::io(&self.folder(), &error))?;
        }
        Ok(())
    }

    pub fn list(&self) -> Result<Vec<Sheet>, StoreError> {
        let state = self.on_state()?;
        self.folder_names()?
            .iter()
            .map(|name| self.sheet(&state, name))
            .collect()
    }

    pub fn show(&self, id: &str) -> Result<Sheet, StoreError> {
        let state = self.on_state()?;
        let name = self.existing(id)?;
        self.sheet(&state, &name)
    }

    pub fn check(&self, shown: &Sheet, program: Option<&Path>) -> Result<(), StoreError> {
        self.checked(shown, program).map(|_| ())
    }

    pub fn enable(&self, shown: &Sheet, program: Option<&Path>) -> Result<(), StoreError> {
        let (loaded, program) = self.checked(shown, program)?;
        let id = &shown.folder;
        let routes: Vec<String> = loaded
            .manifest
            .used_routes()
            .map(|(_, route)| route_key(route.input, route.output))
            .collect();
        lock_file::update(&self.root, |state| {
            state
                .preferred
                .retain(|route, preferred| preferred != id || routes.contains(route));
            state.enabled.insert(
                id.clone(),
                Pinned {
                    manifest: loaded.hash,
                    files: loaded.manifest.files,
                    routes,
                    program,
                    changed: false,
                },
            );
            Ok(())
        })
    }

    pub fn disable(&self, id: &str) -> Result<(), StoreError> {
        lock_file::update(&self.root, |state| match forget(state, id) {
            true => Ok(()),
            false => Err(StoreError::NotEnabled(id.to_string())),
        })
    }

    pub fn removable(&self, id: &str) -> Result<PathBuf, StoreError> {
        self.existing(id)?;
        if !is_id(id) {
            return Err(StoreError::NotUsable {
                id: id.to_string(),
                reason: "its folder name is not an add-on id, so delete the folder yourself"
                    .to_string(),
            });
        }
        Ok(self.folder().join(id))
    }

    pub fn remove(&self, id: &str) -> Result<(), StoreError> {
        let path = self.removable(id)?;
        lock_file::update(&self.root, |state| {
            forget(state, id);
            Ok(())
        })?;
        std::fs::remove_dir_all(&path).map_err(|error| StoreError::NotRemoved {
            reason: clean(&error.to_string()),
            path,
        })
    }

    pub fn prefer(&self, id: &str, input: &str, output: &str) -> Result<(), StoreError> {
        self.on_state()?;
        let route = route_key(input, output);
        lock_file::update(&self.root, |state| {
            let pinned = state.enabled.get(id).filter(|pinned| !pinned.changed);
            let Some(pinned) = pinned else {
                return Err(StoreError::NotEnabled(id.to_string()));
            };
            if !pinned.routes.contains(&route) {
                return Err(StoreError::NoSuchRoute {
                    id: id.to_string(),
                    route,
                });
            }
            state.preferred.insert(route, id.to_string());
            Ok(())
        })
    }

    pub fn claims(&self) -> Result<BTreeMap<String, Vec<String>>, StoreError> {
        let state = self.on_state()?;
        let names = self.folder_names()?;
        let keys = state.enabled.values().flat_map(|pinned| &pinned.routes);
        Ok(keys
            .map(|key| {
                let ids = match state.preferred.get(key) {
                    Some(id) => vec![id.clone()],
                    None => claimed(&state, &names, key)
                        .into_iter()
                        .map(|(id, _)| id.clone())
                        .collect(),
                };
                (key.clone(), ids)
            })
            .collect())
    }

    pub fn resolve(&self, route: &AddonRoute) -> Result<Enabled, Refusal> {
        let state = self.on_state()?;
        let names = self.folder_names()?;
        let key = route_key(route.input, route.output);
        let claimed = claimed(&state, &names, &key);
        let preferred = state.preferred.get(&key);
        if let Some(id) = preferred.filter(|id| !claimed.iter().any(|(found, _)| found == id)) {
            return Err(Refusal::Changed(id.clone()));
        }
        let (id, pinned) = match claimed[..] {
            [] => return Err(self.why_unclaimed(&state, &names, route)),
            [only] => only,
            _ => match claimed.iter().find(|(id, _)| Some(*id) == preferred) {
                Some(chosen) => *chosen,
                None => {
                    let ids = claimed.iter().map(|(id, _)| (*id).clone()).collect();
                    return Err(Refusal::Several(ids));
                }
            },
        };
        let changed = || Refusal::Changed(id.clone());
        if pinned.changed {
            return Err(changed());
        }
        let loaded = match self.load(id) {
            Ok(loaded)
                if loaded.hash == pinned.manifest
                    && self.check_files(id, &pinned.files).is_ok() =>
            {
                loaded
            }
            _ => {
                self.mark_changed(id, pinned)?;
                return Err(changed());
            }
        };
        let folder = self.folder().join(id);
        let Some(executable) = loaded.manifest.executable_here() else {
            return Err(Refusal::Incompatible(id.clone()));
        };
        Ok(Enabled {
            executable: folder.join(executable),
            folder,
            fingerprint: loaded.hash,
            manifest: loaded.manifest,
            program: pinned.program.clone(),
        })
    }

    fn checked(
        &self,
        shown: &Sheet,
        program: Option<&Path>,
    ) -> Result<(Loaded, Option<PathBuf>), StoreError> {
        self.on_state()?;
        let id = &shown.folder;
        let unusable = |reason: String| StoreError::NotUsable {
            id: id.clone(),
            reason,
        };
        self.existing(id)?;
        let loaded = self.load(id).map_err(|error| unusable(error.to_string()))?;
        if Some(&loaded.hash) != shown.fingerprint.as_ref() {
            return Err(StoreError::ChangedSinceShown(id.clone()));
        }
        self.check_files(id, &loaded.manifest.files)
            .map_err(unusable)?;
        if loaded.manifest.executable_here().is_none() {
            return Err(unusable("it has no program for this computer".to_string()));
        }
        let program = confirmed_program(&self.folder(), &loaded.manifest, program)?;
        Ok((loaded, program))
    }

    fn why_unclaimed(&self, state: &State, names: &[OsString], route: &AddonRoute) -> Refusal {
        names
            .iter()
            .filter_map(|name| name.to_str())
            .filter(|id| is_id(id) && !state.enabled.contains_key(*id))
            .find(|id| {
                self.load(id)
                    .is_ok_and(|loaded| claims(&loaded.manifest, route.input, route.output))
            })
            .map_or(Refusal::Missing, |id| Refusal::Disabled(id.to_string()))
    }

    fn state(&self) -> Result<State, StoreError> {
        lock_file::read(&self.root)
            .map_err(|error| StoreError::io(&lock_file::path(&self.root), &error))
    }

    fn on_state(&self) -> Result<State, StoreError> {
        let state = self.state()?;
        state.on.then_some(state).ok_or(StoreError::Off)
    }

    fn mark_changed(&self, id: &str, checked: &Pinned) -> Result<(), StoreError> {
        lock_file::update(&self.root, |state| {
            if let Some(pinned) = state
                .enabled
                .get_mut(id)
                .filter(|pinned| *pinned == checked)
            {
                pinned.changed = true;
            }
            Ok(())
        })
    }

    fn folder_names(&self) -> Result<Vec<OsString>, StoreError> {
        let folder = self.folder();
        let fail = |error| StoreError::io(&folder, &error);
        match plain_folder(&folder) {
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
            found => found.map_err(fail)?,
        }
        let mut names = Vec::new();
        for entry in std::fs::read_dir(&folder).map_err(fail)? {
            let entry = entry.map_err(fail)?;
            if !entry.file_type().map_err(fail)?.is_file() {
                names.push(entry.file_name());
            }
            if names.len() > MAX_FOLDERS {
                return Err(fail(std::io::Error::other(
                    "it holds more than 1,000 folders",
                )));
            }
        }
        names.sort();
        Ok(names)
    }

    fn existing(&self, id: &str) -> Result<OsString, StoreError> {
        let mut parts = Path::new(id).components();
        let single = matches!(parts.next(), Some(Component::Normal(part)) if part == OsStr::new(id))
            && parts.next().is_none();
        self.folder_names()?
            .into_iter()
            .find(|name| single && name == id)
            .ok_or_else(|| StoreError::NotFound(id.to_string()))
    }

    fn load(&self, id: &str) -> Result<Loaded, ManifestError> {
        plain_folder(&self.folder()).map_err(unreadable)?;
        load(&self.folder().join(id), id)
    }

    fn check_files(&self, id: &str, files: &BTreeMap<String, String>) -> Result<(), String> {
        check_files(&self.folder().join(id), files)
    }

    fn sheet(&self, state: &State, name: &OsStr) -> Result<Sheet, StoreError> {
        let shown = clean(&name.to_string_lossy());
        let bare = |status| Sheet {
            folder: shown.clone(),
            status,
            manifest: None,
            fingerprint: None,
            program: None,
            preferred: Vec::new(),
        };
        let Some(id) = name.to_str().filter(|id| is_id(id)) else {
            return Ok(bare(Status::Invalid(
                "its folder name is not a valid add-on id".to_string(),
            )));
        };
        let pinned = state.enabled.get(id);
        let loaded = match self.load(id) {
            Ok(loaded) => loaded,
            Err(error) => {
                if let Some(pinned) = pinned {
                    self.mark_changed(id, pinned)?;
                    return Ok(bare(Status::Changed));
                }
                return Ok(bare(match error {
                    ManifestError::NeedsNewerIqleb => Status::NeedsNewerIqleb,
                    ManifestError::NeedsNewerAddon => Status::NeedsNewerAddon,
                    other => Status::Invalid(other.to_string()),
                }));
            }
        };
        let files = self.check_files(id, &loaded.manifest.files);
        let status = match (pinned, files) {
            (Some(pinned), Ok(()))
                if !pinned.changed
                    && pinned.manifest == loaded.hash
                    && pinned.files == loaded.manifest.files =>
            {
                Status::Enabled
            }
            (Some(pinned), _) => {
                self.mark_changed(id, pinned)?;
                Status::Changed
            }
            (None, Err(reason)) => Status::Invalid(reason),
            (None, Ok(())) if loaded.manifest.executable_here().is_none() => {
                Status::NotForThisComputer
            }
            (None, Ok(())) => Status::Detected,
        };
        Ok(Sheet {
            status,
            fingerprint: Some(loaded.hash),
            manifest: Some(loaded.manifest),
            program: pinned.and_then(|pinned| pinned.program.clone()),
            preferred: state
                .preferred
                .iter()
                .filter(|(_, preferred)| *preferred == id)
                .map(|(route, _)| route.clone())
                .collect(),
            ..bare(Status::Detected)
        })
    }
}

fn forget(state: &mut State, id: &str) -> bool {
    state.preferred.retain(|_, preferred| preferred != id);
    state.enabled.remove(id).is_some()
}

fn route_key(input: &str, output: &str) -> String {
    format!("{input}:{output}")
}

fn claims(manifest: &Manifest, input: &str, output: &str) -> bool {
    manifest
        .used_routes()
        .any(|(_, route)| route.input == input && route.output == output)
}

#[cfg(unix)]
fn can_run(found: &std::fs::Metadata) -> bool {
    use std::os::unix::fs::PermissionsExt;
    found.permissions().mode() & 0o111 != 0
}

#[cfg(not(unix))]
fn can_run(_: &std::fs::Metadata) -> bool {
    true
}

fn unreadable(error: std::io::Error) -> ManifestError {
    ManifestError::Unreadable(clean(&error.to_string()))
}

fn load(folder: &Path, id: &str) -> Result<Loaded, ManifestError> {
    plain_folder(folder).map_err(unreadable)?;
    let bytes = read_plain(&folder.join("addon.json"), MAX_MANIFEST_BYTES).map_err(unreadable)?;
    let mut hash = Sha256::new();
    hash.update(&bytes);
    Ok(Loaded {
        manifest: Manifest::read(&bytes, id)?,
        hash: hex(&hash.finish()),
    })
}

fn check_files(folder: &Path, files: &BTreeMap<String, String>) -> Result<(), String> {
    let mut room = MAX_FILES_BYTES;
    for (name, pinned) in files {
        match hash_plain(&folder.join(name), &mut room) {
            Ok(hash) if &hash == pinned => {}
            Ok(_) => return Err(format!("'{name}' is not the file 'files' describes")),
            Err(error) => return Err(clean(&format!("'{name}' cannot be used: {error}"))),
        }
    }
    Ok(())
}

fn confirmed_program(
    home: &Path,
    manifest: &Manifest,
    program: Option<&Path>,
) -> Result<Option<PathBuf>, StoreError> {
    let refuse = |reason: String| Err(StoreError::Program(reason));
    let (wanted, path) = match (&manifest.program, program) {
        (None, None) => return Ok(None),
        (None, Some(_)) => {
            return refuse(format!(
                "The add-on '{}' uses no other program, so do not name one (--program on the command line).",
                manifest.id
            ))
        }
        (Some(wanted), None) => {
            return refuse(format!(
                "The add-on '{}' needs the program '{}'. Name it with its full path (--program on the command line).",
                manifest.id, wanted.name
            ))
        }
        (Some(wanted), Some(path)) => (wanted, path),
    };
    let shown = clean(&path.display().to_string());
    if !path.is_absolute() || path.to_str().is_none() {
        return refuse(format!(
            "'{shown}' is not a full path. Iqleb never searches for '{}'.",
            wanted.name
        ));
    }
    let inside = std::fs::canonicalize(path)
        .and_then(|path| Ok(path.starts_with(std::fs::canonicalize(home)?)))
        .unwrap_or(false);
    if inside {
        return refuse(format!(
            "'{shown}' is in the add-ons folder. Name the program you installed yourself."
        ));
    }
    if !std::fs::metadata(path).is_ok_and(|found| found.is_file() && can_run(&found)) {
        return refuse(format!("'{shown}' is not a program that can be run."));
    }
    let script = path
        .extension()
        .and_then(OsStr::to_str)
        .is_some_and(|ending| {
            ending.eq_ignore_ascii_case("bat") || ending.eq_ignore_ascii_case("cmd")
        });
    if script {
        return refuse(format!("'{shown}' is a command script, not a program."));
    }
    Ok(Some(path.to_path_buf()))
}

fn claimed<'a>(
    state: &'a State,
    names: &[OsString],
    key: &String,
) -> Vec<(&'a String, &'a Pinned)> {
    state
        .enabled
        .iter()
        .filter(|(id, pinned)| {
            pinned.routes.contains(key) && names.iter().any(|name| name == id.as_str())
        })
        .collect()
}

pub fn open_folder(folder: &Path, program: Option<&Path>) -> Result<Enabled, String> {
    let folder = std::fs::canonicalize(folder).map_err(|error| clean(&error.to_string()))?;
    let id = folder.file_name().and_then(OsStr::to_str).unwrap_or("");
    let loaded = load(&folder, id).map_err(|error| error.to_string())?;
    check_files(&folder, &loaded.manifest.files)?;
    let executable = loaded
        .manifest
        .executable_here()
        .ok_or("it has no program for this computer")?;
    let program =
        confirmed_program(&folder, &loaded.manifest, program).map_err(|error| error.to_string())?;
    Ok(Enabled {
        executable: folder.join(executable),
        fingerprint: loaded.hash,
        manifest: loaded.manifest,
        program,
        folder,
    })
}
