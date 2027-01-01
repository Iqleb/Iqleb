use std::path::{Path, PathBuf};

use iqleb_shell_ext::identity;
use windows::core::{HRESULT, HSTRING, PWSTR};
use windows::ApplicationModel::Package;
use windows::Foundation::Uri;
use windows::Management::Deployment::{AddPackageOptions, PackageManager};
use windows::Wdk::System::SystemServices::RtlGetVersion;
use windows::Win32::Foundation::{ERROR_INSUFFICIENT_BUFFER, ERROR_SUCCESS};
use windows::Win32::Storage::Packaging::Appx::GetCurrentApplicationUserModelId;
use windows::Win32::System::SystemInformation::OSVERSIONINFOW;

const WIN11_MIN_BUILD: u32 = 22000;
const REPLACEABLE_CONFLICTS: [HRESULT; 2] = [
    HRESULT(0x80073CFB_u32 as i32),
    HRESULT(0x80073D0B_u32 as i32),
];

pub fn is_windows_11() -> bool {
    let mut info = OSVERSIONINFOW {
        dwOSVersionInfoSize: std::mem::size_of::<OSVERSIONINFOW>() as u32,
        ..Default::default()
    };
    unsafe {
        let _ = RtlGetVersion(&mut info);
    }
    info.dwBuildNumber >= WIN11_MIN_BUILD
}

fn install_dir() -> std::io::Result<PathBuf> {
    let exe = std::env::current_exe()?;
    exe.parent()
        .map(std::path::Path::to_path_buf)
        .ok_or_else(|| std::io::Error::other("executable has no parent directory"))
}

fn require_install_files_in(dir: &std::path::Path) -> windows::core::Result<()> {
    for file in [identity::SHELL_EXT_DLL_FILE, identity::SPARSE_PACKAGE_FILE] {
        if !dir.join(file).is_file() {
            return Err(to_win_err(std::io::Error::new(
                std::io::ErrorKind::NotFound,
                format!(
                    "{file} is missing next to the executable in {}",
                    dir.display()
                ),
            )));
        }
    }
    Ok(())
}

fn is_replaceable_conflict(error: &windows::core::Error) -> bool {
    REPLACEABLE_CONFLICTS.contains(&error.code())
}

pub fn register_or_replace() -> windows::core::Result<()> {
    require_install_files_in(&install_dir().map_err(to_win_err)?)?;
    register_packaged().or_else(|error| {
        if !is_replaceable_conflict(&error) {
            return Err(error);
        }
        unregister_packaged()?;
        register_packaged()
    })
}

pub fn register_packaged() -> windows::core::Result<()> {
    let dir = install_dir().map_err(to_win_err)?;
    require_install_files_in(&dir)?;
    let msix = dir.join(identity::SPARSE_PACKAGE_FILE);

    let package_uri = Uri::CreateUri(&HSTRING::from(msix.as_os_str()))?;
    let external_uri = Uri::CreateUri(&HSTRING::from(dir.as_os_str()))?;

    let options = AddPackageOptions::new()?;
    options.SetExternalLocationUri(&external_uri)?;
    options.SetForceUpdateFromAnyVersion(true)?;

    let manager = PackageManager::new()?;
    let result = manager
        .AddPackageByUriAsync(&package_uri, &options)?
        .join()?;

    let code = result.ExtendedErrorCode()?;
    if code.is_err() {
        return Err(windows::core::Error::new(
            code,
            result.ErrorText().unwrap_or_default().to_string_lossy(),
        ));
    }
    Ok(())
}

pub fn unregister_packaged() -> windows::core::Result<usize> {
    let manager = PackageManager::new()?;
    let packages = manager.FindPackagesByUserSecurityId(&HSTRING::new())?;

    let mut removed = 0usize;
    for package in packages {
        let id = package.Id()?;
        if id.Name()?.to_string_lossy() != identity::PACKAGE_NAME {
            continue;
        }
        if manager.RemovePackageAsync(&id.FullName()?)?.join().is_ok() {
            removed += 1;
        }
    }
    Ok(removed)
}

fn registered_package() -> Option<Package> {
    let manager = PackageManager::new().ok()?;
    let packages = manager.FindPackagesByUserSecurityId(&HSTRING::new()).ok()?;
    packages.into_iter().find(|package| {
        package
            .Id()
            .and_then(|id| id.Name())
            .is_ok_and(|name| name.to_string_lossy() == identity::PACKAGE_NAME)
    })
}

pub fn is_package_registered() -> bool {
    registered_package().is_some()
}

fn is_full_package_dir(dir: &std::path::Path) -> bool {
    dir.join("AppxManifest.xml").is_file() && !dir.join(identity::SPARSE_PACKAGE_FILE).is_file()
}

pub fn is_full_packaged() -> bool {
    current_aumid().is_some() && is_self_packaged_layout()
}

pub fn is_self_packaged_layout() -> bool {
    install_dir()
        .ok()
        .is_some_and(|dir| is_full_package_dir(&dir))
}

fn external_dir(package: &Package) -> Option<PathBuf> {
    package
        .EffectiveExternalPath()
        .ok()
        .filter(|path| !path.is_empty())
        .map(|path| PathBuf::from(path.to_os_string()))
}

pub(crate) fn is_another_copy(exe: &Path) -> bool {
    let Ok(other) = exe.canonicalize() else {
        return false;
    };
    std::env::current_exe()
        .and_then(|own| own.canonicalize())
        .is_ok_and(|own| own != other)
}

pub fn is_registered_from_another_copy() -> bool {
    registered_package()
        .and_then(|package| external_dir(&package))
        .is_some_and(|dir| is_another_copy(&dir.join(identity::APP_EXE_FILE)))
}

pub fn is_registered_package_complete() -> bool {
    let Some(package) = registered_package() else {
        return false;
    };
    if let Some(dir) = external_dir(&package) {
        return require_install_files_in(&dir).is_ok();
    }
    package
        .EffectivePath()
        .ok()
        .filter(|path| !path.is_empty())
        .or_else(|| package.InstalledPath().ok().filter(|path| !path.is_empty()))
        .is_some_and(|dir| is_full_package_dir(&PathBuf::from(dir.to_os_string())))
}

pub fn current_aumid() -> Option<String> {
    unsafe {
        let mut len: u32 = 0;
        if GetCurrentApplicationUserModelId(&mut len, None) != ERROR_INSUFFICIENT_BUFFER {
            return None;
        }
        let mut buf = vec![0u16; len as usize];
        if GetCurrentApplicationUserModelId(&mut len, Some(PWSTR(buf.as_mut_ptr())))
            != ERROR_SUCCESS
        {
            return None;
        }
        let end = (len as usize).saturating_sub(1);
        Some(String::from_utf16_lossy(&buf[..end]))
    }
}

fn to_win_err(e: std::io::Error) -> windows::core::Error {
    windows::core::Error::new(windows::Win32::Foundation::E_FAIL, e.to_string())
}

#[cfg(test)]
mod tests;
