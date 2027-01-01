use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const ASIDE_PREFIX: &str = "xtask-running-";
const RELINKING_COMMANDS: &[&str] = &["preflight", "merge-check", "test", "test-map"];

pub(crate) fn relinks_itself(args: &[String]) -> bool {
    args.first()
        .is_some_and(|command| RELINKING_COMMANDS.contains(&command.as_str()))
        && !args.iter().any(|arg| arg == "--help" || arg == "-h")
}

pub(crate) fn step_aside() {
    if !cfg!(windows) {
        return;
    }
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let checkout = crate::repo_root().ok();
    let target = checkout
        .as_deref()
        .and_then(|checkout| target_directory(metadata_command(checkout)));
    if !can_be_relinked(&exe, checkout.as_deref(), target.as_deref()) {
        return;
    }
    remove_stale(&exe);
    if let Err(error) = rename_aside(&exe) {
        eprintln!("xtask: could not move the running executable aside: {error}");
    }
}

fn can_be_relinked(exe: &Path, checkout: Option<&Path>, target: Option<&Path>) -> bool {
    let (Ok(exe), Some(checkout)) = (exe.canonicalize(), checkout) else {
        return true;
    };
    checkout
        .canonicalize()
        .map_or(true, |dir| exe.starts_with(dir))
        || target.is_some_and(|dir| dir.canonicalize().is_ok_and(|dir| exe.starts_with(dir)))
}

fn metadata_command(checkout: &Path) -> Command {
    let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    let mut command = Command::new(cargo);
    command
        .args([
            "metadata",
            "--no-deps",
            "--offline",
            "--format-version",
            "1",
        ])
        .current_dir(checkout)
        .stdin(Stdio::null())
        .stderr(Stdio::null());
    command
}

fn target_directory(mut metadata: Command) -> Option<PathBuf> {
    let output = metadata
        .output()
        .ok()
        .filter(|output| output.status.success())?;
    let metadata: serde_json::Value = serde_json::from_slice(&output.stdout).ok()?;
    metadata["target_directory"].as_str().map(PathBuf::from)
}

fn rename_aside(exe: &Path) -> std::io::Result<PathBuf> {
    let aside = exe.with_file_name(format!("{ASIDE_PREFIX}{}.exe", std::process::id()));
    std::fs::rename(exe, &aside)?;
    std::fs::copy(&aside, exe)?;
    Ok(aside)
}

fn remove_stale(exe: &Path) {
    let Some(entries) = exe.parent().and_then(|dir| std::fs::read_dir(dir).ok()) else {
        return;
    };
    for entry in entries.flatten() {
        if entry
            .file_name()
            .to_string_lossy()
            .starts_with(ASIDE_PREFIX)
        {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

#[cfg(test)]
mod tests;
