use std::path::{Path, PathBuf};
use std::process::Command;

use crate::preflight::pnpm_program;

mod all;
mod clean;
mod explorer;
pub(crate) use all::*;
pub(crate) use clean::*;
pub(crate) use explorer::*;

pub(crate) const USAGE: &str = "\
usage: cargo xtask run <cli|desktop|explorer|all> [-- <args>...]
       cargo xtask build-all [--release]
       cargo xtask clean

run commands:
  cli       Run the CLI binary (iqleb) with optional forwarded arguments.
  desktop   Launch the desktop application (builds frontend assets first).
            Pass --dev for hot-reloading dev server via Tauri CLI.
  explorer  Build and stage the Windows Shell Extension for local testing.
            Pass --probe or file arguments to probe context menus in-process.
  all       Build and verify CLI, Desktop, and Explorer products together.

clean:
  Purge node_modules/.vite, dist/, and temporary staging build artifacts.
";

const BUILT_FRONTEND: [&str; 2] = ["--features", "iqleb/custom-protocol"];

const APP_EXE: &str = if cfg!(windows) {
    "iqleb-app.exe"
} else {
    "iqleb-app"
};

fn stage_shell_extension(
    repo_root: &Path,
    profile_dir: &str,
    out_dir: &Path,
) -> Result<PathBuf, String> {
    let dll_name = if cfg!(windows) {
        "iqleb_shell_ext.dll"
    } else if cfg!(target_os = "macos") {
        "libiqleb_shell_ext.dylib"
    } else {
        "libiqleb_shell_ext.so"
    };
    let target = repo_root.join("target");
    let built_dll = target.join(profile_dir).join(dll_name);
    if !built_dll.exists() {
        return Err(format!("Explorer DLL not found at {}", built_dll.display()));
    }
    std::fs::create_dir_all(out_dir).map_err(|e| format!("creating {}: {e}", out_dir.display()))?;
    let staged_dll = out_dir.join(dll_name);
    std::fs::copy(&built_dll, &staged_dll).map_err(|e| {
        format!(
            "copying {} -> {}: {e}",
            built_dll.display(),
            staged_dll.display()
        )
    })?;
    let package = iqleb_shell_ext::identity::SPARSE_PACKAGE_FILE;
    for (built, name) in [
        (target.join(profile_dir).join(APP_EXE), APP_EXE),
        (target.join(package), package),
    ] {
        if built.exists() {
            let _ = std::fs::copy(&built, out_dir.join(name));
        }
    }
    Ok(staged_dll)
}

fn run_command(dir: &Path, program: &str, args: &[&str]) -> Result<(), String> {
    let status = Command::new(program)
        .current_dir(dir)
        .args(args)
        .status()
        .map_err(|e| format!("failed to execute {program}: {e}"))?;
    if !status.success() {
        return Err(format!("{program} exited with {status}"));
    }
    Ok(())
}

pub(crate) fn run(args: &[String]) -> Result<(), String> {
    let sub = args.first().map(String::as_str);
    match sub {
        Some("cli") => run_cli(&args[1..]),
        Some("desktop") => run_desktop(&args[1..]),
        Some("explorer") => run_explorer(&args[1..]),
        Some("all") => run_all(&args[1..]),
        Some("--help" | "-h" | "help") | None => {
            println!("{USAGE}");
            Ok(())
        }
        Some(other) => Err(format!("unknown run subcommand '{other}'\n{USAGE}")),
    }
}

pub(crate) fn run_cli(args: &[String]) -> Result<(), String> {
    let repo_root = crate::repo_root()?;
    let mut cargo_args = vec!["run", "-p", "iqleb-cli"];
    let mut forwarded = Vec::new();
    let mut in_forward = false;
    let mut release = false;

    for arg in args {
        if in_forward {
            forwarded.push(arg.as_str());
        } else if arg == "--" {
            in_forward = true;
        } else if arg == "--release" {
            release = true;
        } else {
            forwarded.push(arg.as_str());
        }
    }

    if release {
        cargo_args.push("--release");
    }
    if !forwarded.is_empty() {
        cargo_args.push("--");
        cargo_args.extend(forwarded);
    }

    run_command(&repo_root, "cargo", &cargo_args)
}

fn desktop_cargo_args<'a>(release: bool, forwarded: &[&'a str]) -> Vec<&'a str> {
    let mut cargo_args = vec!["run", "-p", "iqleb", "--bin", "iqleb-app"];
    cargo_args.extend(BUILT_FRONTEND);
    if release {
        cargo_args.push("--release");
    }
    if !forwarded.is_empty() {
        cargo_args.push("--");
        cargo_args.extend(forwarded);
    }
    cargo_args
}

pub(crate) fn run_desktop(args: &[String]) -> Result<(), String> {
    let repo_root = crate::repo_root()?;
    let mut is_dev = false;
    let mut release = false;
    let mut forwarded = Vec::new();
    let mut in_forward = false;

    for arg in args {
        if in_forward {
            forwarded.push(arg.as_str());
        } else if arg == "--" {
            in_forward = true;
        } else if arg == "--dev" {
            is_dev = true;
        } else if arg == "--release" {
            release = true;
        } else {
            forwarded.push(arg.as_str());
        }
    }

    if is_dev {
        let pnpm = pnpm_program();
        return run_command(&repo_root, pnpm, &["tauri", "dev"]);
    }

    let pnpm = pnpm_program();
    run_command(&repo_root, pnpm, &["build"])?;

    run_command(
        &repo_root,
        "cargo",
        &desktop_cargo_args(release, &forwarded),
    )
}

#[cfg(test)]
mod tests;
