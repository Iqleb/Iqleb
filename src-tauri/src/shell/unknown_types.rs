use std::io::ErrorKind;

use iqleb_formats::{COMPRESSION_EXTENSIONS, INPUT_EXTENSIONS};
use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_SET_VALUE};
use winreg::RegKey;

use super::open_with::announce;
use super::registry::delete_if_empty;

const CLASSES: &str = r"Software\Classes";
const MARKER: &str = "IqlebMenu";

fn extensions() -> impl Iterator<Item = &'static str> {
    INPUT_EXTENSIONS
        .iter()
        .chain(COMPRESSION_EXTENSIONS)
        .copied()
}

fn key_path(ext: &str) -> String {
    format!(r"{CLASSES}\.{ext}")
}

fn add_missing(
    extensions: impl Iterator<Item = &'static str>,
    known_to_the_machine: impl Fn(&str) -> bool,
) -> (bool, std::io::Result<()>) {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    change_each(
        extensions.filter(|ext| {
            hkcu.open_subkey(key_path(ext))
                .is_err_and(|error| error.kind() == ErrorKind::NotFound)
                && !known_to_the_machine(ext)
        }),
        |ext| {
            let (key, _) = hkcu.create_subkey(key_path(ext))?;
            key.set_value(MARKER, &"").inspect_err(|_| {
                delete_if_empty(&hkcu, &key_path(ext));
            })
        },
    )
}

fn remove_added() -> (bool, std::io::Result<()>) {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let classes = match hkcu.open_subkey(CLASSES) {
        Ok(classes) => classes,
        Err(e) if e.kind() == ErrorKind::NotFound => return (false, Ok(())),
        Err(e) => return (false, Err(e)),
    };
    remove_entries(&hkcu, classes.enum_keys())
}

fn remove_entries(
    hkcu: &RegKey,
    entries: impl Iterator<Item = std::io::Result<String>>,
) -> (bool, std::io::Result<()>) {
    let mut previous_failed = false;
    let marked: Vec<_> = entries
        .take_while(|entry| {
            let repeated_failure = previous_failed && entry.is_err();
            previous_failed = entry.is_err();
            !repeated_failure
        })
        .filter_map(|entry| {
            let name = match entry {
                Ok(name) if name.starts_with('.') => name,
                Ok(_) => return None,
                Err(e) => return Some(Err(e)),
            };
            let path = format!(r"{CLASSES}\{name}");
            match hkcu
                .open_subkey(&path)
                .and_then(|key| key.get_raw_value(MARKER))
            {
                Ok(_) => Some(Ok(path)),
                Err(e) if e.kind() == ErrorKind::NotFound => None,
                Err(e) => Some(Err(e)),
            }
        })
        .collect();
    change_each(marked.into_iter(), |entry| {
        let path = entry?;
        hkcu.open_subkey_with_flags(&path, KEY_SET_VALUE)?
            .delete_value(MARKER)?;
        delete_if_empty(hkcu, &path);
        Ok(())
    })
}

fn change_each<T>(
    items: impl Iterator<Item = T>,
    change: impl Fn(T) -> std::io::Result<()>,
) -> (bool, std::io::Result<()>) {
    let mut changed = false;
    let mut outcome = Ok(());
    for item in items {
        match change(item) {
            Ok(()) => changed = true,
            Err(error) => outcome = Err(error),
        }
    }
    (changed, outcome)
}

pub(super) fn register() -> std::io::Result<()> {
    let machine = RegKey::predef(HKEY_LOCAL_MACHINE);
    announced(add_missing(extensions(), |ext| {
        machine.open_subkey(key_path(ext)).is_ok()
    }))
}

pub(super) fn unregister() -> std::io::Result<()> {
    announced(remove_added())
}

fn announced((changed, outcome): (bool, std::io::Result<()>)) -> std::io::Result<()> {
    if changed {
        announce();
    }
    outcome
}

#[cfg(test)]
mod tests;
