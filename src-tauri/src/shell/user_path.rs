use std::io;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;

use windows_sys::Win32::UI::WindowsAndMessaging::{
    SendMessageTimeoutW, HWND_BROADCAST, SMTO_ABORTIFHUNG, WM_SETTINGCHANGE,
};
use winreg::enums::{RegType, HKEY_CURRENT_USER, KEY_READ, KEY_SET_VALUE};
use winreg::{RegKey, RegValue};

use crate::shell_common::{with_entry, without_entry};

const BROADCAST_TIMEOUT_MS: u32 = 5_000;

fn read(environment: &RegKey) -> io::Result<(Vec<u16>, RegType)> {
    let value = match environment.get_raw_value("Path") {
        Ok(value) => value,
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            return Ok((Vec::new(), RegType::REG_EXPAND_SZ))
        }
        Err(e) => return Err(e),
    };
    if !matches!(value.vtype, RegType::REG_SZ | RegType::REG_EXPAND_SZ) {
        return Err(io::Error::other("the user's Path value is not text"));
    }
    let mut units: Vec<u16> = value
        .bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| u16::from_le_bytes(*pair))
        .collect();
    while units.last() == Some(&0) {
        units.pop();
    }
    Ok((units, value.vtype))
}

fn write(environment: &RegKey, units: &[u16], vtype: RegType) -> io::Result<()> {
    if units.is_empty() {
        return environment.delete_value("Path");
    }
    let bytes: Vec<u8> = units
        .iter()
        .chain(std::iter::once(&0))
        .flat_map(|unit| unit.to_le_bytes())
        .collect();
    environment.set_raw_value(
        "Path",
        &RegValue {
            bytes: bytes.into(),
            vtype,
        },
    )
}

fn open() -> io::Result<RegKey> {
    RegKey::predef(HKEY_CURRENT_USER)
        .create_subkey_with_flags("Environment", KEY_READ | KEY_SET_VALUE)
        .map(|(key, _)| key)
}

fn units_of(dir: &Path) -> Vec<u16> {
    dir.as_os_str().encode_wide().collect()
}

fn add(dir: &Path) -> io::Result<bool> {
    let environment = open()?;
    let (path, vtype) = read(&environment)?;
    match with_entry(&path, &units_of(dir)).map_err(io::Error::other)? {
        Some(added) => write(&environment, &added, vtype).map(|()| true),
        None => Ok(false),
    }
}

fn remove(dir: &Path) -> io::Result<bool> {
    let environment = open()?;
    let (path, vtype) = read(&environment)?;
    match without_entry(&path, &units_of(dir)) {
        Some(left) => write(&environment, &left, vtype).map(|()| true),
        None => Ok(false),
    }
}

fn announce() {
    let name: Vec<u16> = "Environment\0".encode_utf16().collect();
    unsafe {
        SendMessageTimeoutW(
            HWND_BROADCAST,
            WM_SETTINGCHANGE,
            0,
            name.as_ptr() as isize,
            SMTO_ABORTIFHUNG,
            BROADCAST_TIMEOUT_MS,
            std::ptr::null_mut(),
        );
    }
}

fn change(
    apply: fn(&Path) -> io::Result<bool>,
    changed: &str,
    unchanged: &str,
    failed: &str,
) -> i32 {
    let outcome = std::env::current_exe().and_then(|exe| {
        let dir = exe
            .parent()
            .ok_or_else(|| io::Error::other("executable has no parent directory"))?;
        apply(dir).map(|did| (did, dir.display().to_string()))
    });
    match outcome {
        Ok((true, dir)) => {
            announce();
            println!("{changed}: {dir}");
            0
        }
        Ok((false, dir)) => {
            println!("{unchanged}: {dir}");
            0
        }
        Err(e) => {
            eprintln!("{failed}: {e}");
            1
        }
    }
}

pub(crate) fn add_to_user_path() -> i32 {
    change(
        add,
        "Added to your PATH",
        "Already in your PATH",
        "failed to add Iqleb to your PATH",
    )
}

pub(crate) fn remove_from_user_path() -> i32 {
    change(
        remove,
        "Removed from your PATH",
        "Not in your PATH",
        "failed to remove Iqleb from your PATH",
    )
}

#[cfg(test)]
mod tests;
