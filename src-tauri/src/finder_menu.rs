use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use serde::Serialize;
use serde_json::{json, Map, Value};

use crate::error::{system_error, AppError, AppErrorKind};
use crate::settings::{read_settings, update_settings, CONFIG_DIR_ENV};

const SETTING: &str = "finderMenu";
const NAME: &str = "Convert with Iqleb.workflow";
const MARKER: &str = "Contents/Resources/iqleb-cli-path";
const PBS: &str = "/System/Library/CoreServices/pbs";
const DEFAULTS: &str = "/usr/bin/defaults";
const SERVICE: &str = r#""(null) - Convert with Iqleb - runWorkflowAsService""#;
const SWITCHED_ON: &str = "<dict><key>presentation_modes</key><dict>\
    <key>ContextMenu</key><true/>\
    <key>FinderPreview</key><true/>\
    <key>ServicesMenu</key><true/>\
    </dict></dict>";

static CHANGING: Mutex<()> = Mutex::new(());

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
pub(crate) enum FinderMenuState {
    Installed,
    Absent,
    MoveToApplications,
    OtherMenuExists,
    Unavailable,
}

#[derive(Debug, Clone, Copy, Serialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
pub(crate) struct FinderMenu {
    enabled: bool,
    state: FinderMenuState,
}

struct Places {
    services: PathBuf,
    cli: PathBuf,
    workflow: PathBuf,
    transient: bool,
}

impl Places {
    fn menu(&self) -> PathBuf {
        self.services.join(NAME)
    }

    fn files(&self) -> io::Result<Vec<(PathBuf, Vec<u8>)>> {
        let mut recorded = self.cli.as_os_str().as_encoded_bytes().to_vec();
        recorded.push(b'\n');
        let mut files = vec![(PathBuf::from(MARKER), recorded)];
        read_tree(&self.workflow, Path::new(""), &mut files)?;
        Ok(files)
    }
}

fn read_tree(root: &Path, below: &Path, files: &mut Vec<(PathBuf, Vec<u8>)>) -> io::Result<()> {
    for entry in fs::read_dir(root.join(below))? {
        let entry = entry?;
        let file = below.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            read_tree(root, &file, files)?;
        } else {
            let bytes = fs::read(root.join(&file))?;
            files.push((file, bytes));
        }
    }
    Ok(())
}

fn locate(
    os: &str,
    overridden: bool,
    exe: &Path,
    home: &Path,
    read_only: impl Fn(&Path) -> bool,
) -> Option<Places> {
    if os != "macos" || overridden {
        return None;
    }
    let programs = exe.parent().filter(|dir| dir.ends_with("Contents/MacOS"))?;
    let contents = programs.parent()?;
    contents.parent()?.extension().filter(|ext| *ext == "app")?;
    let cli = programs.join("iqleb");
    let workflow = contents.join("Resources").join(NAME);
    let translocated = exe
        .components()
        .any(|part| part.as_os_str() == "AppTranslocation");
    (cli.is_file() && workflow.is_dir()).then(|| Places {
        services: home.join("Library/Services"),
        transient: translocated || read_only(programs),
        cli,
        workflow,
    })
}

#[cfg(unix)]
fn read_only(dir: &Path) -> bool {
    use std::ffi::{c_char, c_int, CString};
    use std::os::unix::ffi::OsStrExt;

    extern "C" {
        fn access(path: *const c_char, mode: c_int) -> c_int;
    }
    const WRITE: c_int = 2;

    CString::new(dir.as_os_str().as_bytes()).is_ok_and(|dir| {
        let refused = unsafe { access(dir.as_ptr(), WRITE) } != 0;
        refused && io::Error::last_os_error().kind() == io::ErrorKind::ReadOnlyFilesystem
    })
}

#[cfg(not(unix))]
fn read_only(_: &Path) -> bool {
    false
}

fn current() -> Option<Places> {
    locate(
        std::env::consts::OS,
        std::env::var_os(CONFIG_DIR_ENV).is_some(),
        &std::env::current_exe().ok()?,
        &std::env::home_dir()?,
        read_only,
    )
}

fn state(places: Option<&Places>) -> FinderMenuState {
    let Some(places) = places else {
        return FinderMenuState::Unavailable;
    };
    let menu = places.menu();
    if places.transient {
        FinderMenuState::MoveToApplications
    } else if menu.join(MARKER).is_file() {
        FinderMenuState::Installed
    } else if menu.symlink_metadata().is_ok() {
        FinderMenuState::OtherMenuExists
    } else {
        FinderMenuState::Absent
    }
}

fn apply(places: &Places, enabled: bool) -> io::Result<bool> {
    let menu = places.menu();
    let ours = menu.join(MARKER).is_file();
    if !ours && menu.symlink_metadata().is_ok() {
        return Ok(false);
    }
    if !enabled {
        if ours {
            fs::remove_dir_all(&menu)?;
        }
        return Ok(ours);
    }
    if places.transient {
        return Ok(false);
    }
    let files = places.files()?;
    let same = |(file, bytes): &(PathBuf, Vec<u8>)| {
        fs::read(menu.join(file)).is_ok_and(|now| now == *bytes)
    };
    if files.iter().all(same) {
        return Ok(false);
    }
    install(&places.services, &menu, &files)?;
    Ok(true)
}

fn install(services: &Path, menu: &Path, files: &[(PathBuf, Vec<u8>)]) -> io::Result<()> {
    fs::create_dir_all(services)?;
    let stage = tempfile::Builder::new()
        .prefix(".iqleb-stage-")
        .tempdir_in(services)?;
    let built = stage.path().join("new");
    for (file, bytes) in files {
        let path = built.join(file);
        fs::create_dir_all(path.parent().unwrap_or(&built))?;
        fs::write(&path, bytes)?;
        #[cfg(unix)]
        if file.extension().is_some_and(|ext| ext == "sh") {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&path, fs::Permissions::from_mode(0o755))?;
        }
    }
    if menu.exists() {
        fs::rename(menu, stage.path().join("old"))?;
    }
    fs::rename(&built, menu)
}

fn wanted(settings: &Map<String, Value>) -> bool {
    settings.get(SETTING) != Some(&Value::Bool(false))
}

fn changing() -> MutexGuard<'static, ()> {
    CHANGING.lock().unwrap_or_else(PoisonError::into_inner)
}

fn run(program: &str, arguments: &[&str]) {
    let _ = std::process::Command::new(program).args(arguments).status();
}

fn register(added: bool, mut run: impl FnMut(&str, &[&str])) {
    if added {
        let entry = [
            "write",
            "pbs",
            "NSServicesStatus",
            "-dict-add",
            SERVICE,
            SWITCHED_ON,
        ];
        run(DEFAULTS, &entry);
        run(PBS, &["-flush"]);
    }
    run(PBS, &["-update"]);
}

fn change(
    places: Option<&Places>,
    setting: impl FnOnce() -> Result<bool, AppError>,
    run: impl FnMut(&str, &[&str]),
) -> Result<FinderMenu, AppError> {
    let guard = changing();
    let enabled = setting()?;
    let mut written = false;
    let mut added = false;
    if let Some(places) = places {
        let missing = !places.menu().exists();
        written = apply(places, enabled)
            .map_err(|reason| system_error(AppErrorKind::AppFileFailed, &places.menu(), reason))?;
        added = written && missing;
    }
    let state = state(places);
    drop(guard);
    if written {
        register(added, run);
    }
    Ok(FinderMenu { enabled, state })
}

pub(crate) fn refresh_on_start(app: &tauri::AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        if let Some(places) = current() {
            let setting = || Ok(wanted(&read_settings(&app)));
            if let Err(error) = change(Some(&places), setting, run) {
                eprintln!("iqleb: the Finder menu was not updated: {}", error.message);
            }
        }
    });
}

fn status(
    places: Option<&Places>,
    setting: impl Fn() -> bool,
    run: impl FnMut(&str, &[&str]),
) -> FinderMenu {
    change(places, || Ok(setting()), run).unwrap_or_else(|_| FinderMenu {
        enabled: setting(),
        state: state(places),
    })
}

#[tauri::command(async)]
pub(crate) fn finder_menu_status(app: tauri::AppHandle) -> FinderMenu {
    status(current().as_ref(), || wanted(&read_settings(&app)), run)
}

#[tauri::command(async)]
pub(crate) fn set_finder_menu(
    app: tauri::AppHandle,
    enabled: bool,
) -> Result<FinderMenu, AppError> {
    let setting = || {
        update_settings(&app, json!({ SETTING: enabled }))?;
        Ok(wanted(&read_settings(&app)))
    };
    change(current().as_ref(), setting, run)
}

#[cfg(test)]
mod tests;
