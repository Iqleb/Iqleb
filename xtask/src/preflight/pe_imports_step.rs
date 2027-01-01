use std::ffi::OsString;
use std::path::Path;

use super::disk::target_dir_from;
use super::exec::run_command;

pub(super) const STEP: &str = "pe-imports";
pub(super) const BUILD_ARGS: &[&str] = &[
    "build",
    "--locked",
    "-p",
    "iqleb-cli",
    "-p",
    "iqleb-shell-ext",
];

pub(super) fn host_skip(windows_host: bool) -> Option<String> {
    (!windows_host).then(|| {
        "Windows host only: reads the import tables of the iqleb.exe and \
         iqleb_shell_ext.dll it builds"
            .to_string()
    })
}

pub(super) fn files(target: &Path) -> Vec<String> {
    ["iqleb.exe", "iqleb_shell_ext.dll"]
        .iter()
        .map(|name| target.join("debug").join(name).display().to_string())
        .collect()
}

pub(super) fn run(repo_root: &Path, target_var: Option<OsString>) -> Result<(), String> {
    run_with(repo_root, target_var, |root, args| {
        run_command(root, "cargo", args)
    })
}

pub(super) fn run_with(
    repo_root: &Path,
    target_var: Option<OsString>,
    build: impl FnOnce(&Path, &[&str]) -> Result<(), String>,
) -> Result<(), String> {
    build(repo_root, BUILD_ARGS)?;
    crate::pe_imports::run(&files(&target_dir_from(repo_root, target_var)))
}
