use iqleb_shell_ext::identity::APP_EXE_FILE;
use windows::Win32::UI::Shell::{SHChangeNotify, SHCNE_ASSOCCHANGED, SHCNF_IDLIST};
use winreg::enums::{HKEY_CURRENT_USER, KEY_READ, KEY_SET_VALUE, REG_CREATED_NEW_KEY};
use winreg::RegKey;

use crate::shell_strings::APP_NAME;

const OWNER: &str = "IqlebCommand";
const OPEN: &str = r"shell\open\command";

const EXTENSIONS: [&str; 21] = [
    "parquet", "arrow", "feather", "avro", "orc", "jsonl", "ndjson", "json", "sqlite", "sqlite3",
    "db", "msgpack", "mpk", "cbor", "bson", "psv", "geojson", "gpkg", "dbf", "dta", "xpt",
];

fn key_path() -> String {
    format!(r"Software\Classes\Applications\{APP_EXE_FILE}")
}

fn supported_types() -> Vec<String> {
    EXTENSIONS.iter().map(|ext| format!(".{ext}")).collect()
}

fn command() -> std::io::Result<String> {
    Ok(format!("\"{}\" \"%1\"", std::env::current_exe()?.display()))
}

fn is_current(hkcu: &RegKey, command: &str) -> bool {
    let current = || -> std::io::Result<bool> {
        let key = hkcu.open_subkey(key_path())?;
        let stored: String = key.open_subkey(r"shell\open\command")?.get_value("")?;
        let types = key.open_subkey("SupportedTypes")?;
        Ok(stored == command
            && supported_types()
                .iter()
                .all(|ext| types.get_raw_value(ext).is_ok()))
    };
    current().unwrap_or(false)
}

pub(super) fn announce() {
    unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None) };
}

pub(super) fn register() -> std::io::Result<()> {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let command = command()?;
    if is_current(&hkcu, &command) {
        return Ok(());
    }
    let (key, disposition) = hkcu.create_subkey(key_path())?;
    if matches!(disposition, REG_CREATED_NEW_KEY) {
        key.set_value(OWNER, &command)?;
    } else if key.get_value::<String, _>(OWNER).as_ref().ok() != Some(&command) {
        return Ok(());
    }
    let (open, _) = key.create_subkey(OPEN)?;
    set_missing(&open, "", &command)?;
    set_missing(&key, "FriendlyAppName", APP_NAME)?;
    let (types, _) = key.create_subkey("SupportedTypes")?;
    for extension in supported_types() {
        set_missing(&types, &extension, "")?;
    }
    announce();
    Ok(())
}

fn set_missing(key: &RegKey, name: &str, value: &str) -> std::io::Result<()> {
    match key.get_raw_value(name) {
        Ok(_) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => key.set_value(name, &value),
        Err(e) => Err(e),
    }
}

fn remove_matching(key: &RegKey, name: &str, value: &str) -> std::io::Result<()> {
    if key.get_value::<String, _>(name).ok().as_deref() == Some(value) {
        key.delete_value(name)?;
    }
    Ok(())
}

fn remove(hkcu: &RegKey) -> std::io::Result<bool> {
    let access = KEY_READ | KEY_SET_VALUE;
    let key = match hkcu.open_subkey_with_flags(key_path(), access) {
        Ok(key) => key,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(e),
    };
    let command = command()?;
    if key.get_value::<String, _>(OWNER).as_ref().ok() != Some(&command) {
        return Ok(false);
    }
    for path in [OPEN, "SupportedTypes"] {
        let sub = match key.open_subkey_with_flags(path, access) {
            Ok(sub) => sub,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(e) => return Err(e),
        };
        if path == OPEN {
            remove_matching(&sub, "", &command)?;
        } else {
            for ext in supported_types() {
                remove_matching(&sub, &ext, "")?;
            }
        }
    }
    remove_matching(&key, "FriendlyAppName", APP_NAME)?;
    key.delete_value(OWNER)?;
    for path in [OPEN, r"shell\open", "shell", "SupportedTypes"] {
        super::registry::delete_if_empty(&key, path);
    }
    super::registry::delete_if_empty(hkcu, &key_path());
    Ok(true)
}

pub(super) fn unregister() -> std::io::Result<()> {
    if remove(&RegKey::predef(HKEY_CURRENT_USER))? {
        announce();
    }
    Ok(())
}

#[cfg(test)]
mod tests;
