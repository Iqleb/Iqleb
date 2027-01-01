use std::path::{Path, PathBuf};
use std::process::Command;

pub(super) const STEP: &str = "other-platform";

#[derive(Debug, PartialEq, Eq)]
pub(super) struct Plan {
    pub target: &'static str,
    pub compiler: &'static str,
    pub excluded: &'static [&'static str],
    pub env: &'static [(&'static str, &'static str)],
}

pub(super) fn plan(windows_host: bool) -> Plan {
    if windows_host {
        Plan {
            target: "x86_64-unknown-linux-gnu",
            compiler: "zig",
            excluded: &["iqleb"],
            env: &[
                (
                    "CC_x86_64_unknown_linux_gnu",
                    "zig cc -target x86_64-linux-gnu",
                ),
                ("AR_x86_64_unknown_linux_gnu", "zig ar"),
                ("CRATE_CC_NO_DEFAULTS", "1"),
            ],
        }
    } else {
        Plan {
            target: "x86_64-pc-windows-gnu",
            compiler: "x86_64-w64-mingw32-gcc",
            excluded: &[],
            env: &[],
        }
    }
}

pub(super) fn clippy_args(plan: &Plan) -> Vec<&'static str> {
    let mut args = vec![
        "clippy",
        "--target",
        plan.target,
        "--workspace",
        "--all-targets",
        "--locked",
    ];
    for package in plan.excluded {
        args.extend(["--exclude", package]);
    }
    args.extend(["--", "-D", "warnings"]);
    args
}

pub(super) fn is_rust_input(path: &str) -> bool {
    let path = path.trim();
    path.ends_with(".rs")
        || path == "Cargo.lock"
        || path == "rust-toolchain.toml"
        || path == "Cargo.toml"
        || path.ends_with("/Cargo.toml")
}

pub(super) enum Gate {
    Run,
    Skip(String),
    Fail(String),
}

pub(super) fn touches_dependencies(paths: &Result<Vec<String>, String>) -> bool {
    paths
        .iter()
        .flatten()
        .map(|path| path.trim())
        .any(|path| path == "Cargo.toml" || path == "Cargo.lock" || path.ends_with("/Cargo.toml"))
}

pub(super) fn gate(toolchain_skip: Option<String>, dependency_diff: bool, allowed: bool) -> Gate {
    match toolchain_skip {
        None => Gate::Run,
        Some(reason) if dependency_diff && allowed => Gate::Skip(format!("{reason} (allowed)")),
        Some(reason) if dependency_diff => Gate::Fail(reason),
        Some(reason) => Gate::Skip(reason),
    }
}

pub(super) fn skip_reason(
    plan: &Plan,
    target_installed: bool,
    compiler_found: bool,
) -> Option<String> {
    if !target_installed {
        return Some(format!(
            "target {0} not installed — run `rustup target add {0}`",
            plan.target
        ));
    }
    if !compiler_found {
        return Some(format!(
            "{} not on PATH — install the C cross toolchain for {}",
            plan.compiler, plan.target
        ));
    }
    None
}

pub(super) fn target_installed(
    repo_root: &Path,
    rustc: &str,
    target: &str,
) -> Result<bool, String> {
    let mut command = Command::new(rustc);
    command
        .current_dir(repo_root)
        .args(["--print", "target-libdir", "--target", target]);
    Ok(super::exec::probe_output(command)?.is_some_and(|output| {
        output.status.success()
            && PathBuf::from(String::from_utf8_lossy(&output.stdout).trim()).is_dir()
    }))
}

pub(super) fn on_path(program: &str) -> bool {
    let name = if cfg!(windows) {
        format!("{program}.exe")
    } else {
        program.to_string()
    };
    std::env::var_os("PATH")
        .is_some_and(|path| std::env::split_paths(&path).any(|dir| dir.join(&name).is_file()))
}
