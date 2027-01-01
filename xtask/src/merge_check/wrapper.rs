use std::path::{Path, PathBuf};
use std::process::Command;

const WRAPPER_STEM: &str = "iqleb-rustc-wrapper";

pub(crate) fn pass_through_status() -> Option<i32> {
    let exe = std::env::current_exe().ok()?;
    if exe.file_stem()? != WRAPPER_STEM {
        return None;
    }
    let mut args = std::env::args_os().skip(1);
    let Some(program) = args.next() else {
        eprintln!("{WRAPPER_STEM}: no program to run");
        return Some(1);
    };
    match Command::new(&program).args(args).status() {
        Ok(status) => Some(status.code().unwrap_or(1)),
        Err(error) => {
            eprintln!("{WRAPPER_STEM}: {}: {error}", program.to_string_lossy());
            Some(1)
        }
    }
}

pub(super) fn workspace_wrapper(target: &Path) -> PathBuf {
    if cfg!(unix) {
        PathBuf::from("/usr/bin/env")
    } else {
        target.join(format!("{WRAPPER_STEM}.exe"))
    }
}

pub(super) fn install_wrapper(target: &Path) -> Result<(), String> {
    if cfg!(unix) {
        return Ok(());
    }
    let wrapper = workspace_wrapper(target);
    let copied = std::env::current_exe().and_then(|exe| {
        std::fs::create_dir_all(target)?;
        std::fs::copy(exe, &wrapper)
    });
    match copied {
        Err(error) if !wrapper.is_file() => Err(format!(
            "could not write the rustc wrapper {}: {error}",
            wrapper.display()
        )),
        _ => Ok(()),
    }
}
