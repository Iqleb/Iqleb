use std::os::windows::ffi::OsStrExt;
use std::path::Path;

use windows::core::PCWSTR;
use windows::Win32::Foundation::{ERROR_CANCELLED, HWND};
use windows::Win32::UI::Shell::{SHOpenWithDialog, OAIF_EXEC, OPENASINFO};

use crate::error::{system_error, AppError, AppErrorKind};

pub(super) fn show(owner: isize, file: &Path) -> Result<(), AppError> {
    let name = nul_terminated(file);
    let request = OPENASINFO {
        pcszFile: PCWSTR(name.as_ptr()),
        pcszClass: PCWSTR::null(),
        oaifInFlags: OAIF_EXEC,
    };
    settle(file, unsafe {
        SHOpenWithDialog(Some(HWND(owner as _)), &request)
    })
}

fn nul_terminated(file: &Path) -> Vec<u16> {
    file.as_os_str().encode_wide().chain([0]).collect()
}

fn settle(file: &Path, shown: windows::core::Result<()>) -> Result<(), AppError> {
    match shown {
        Err(error) if error.code() != ERROR_CANCELLED.to_hresult() => {
            Err(system_error(AppErrorKind::OpenFailed, file, error))
        }
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests;
