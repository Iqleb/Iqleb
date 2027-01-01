use std::path::Path;
use std::process::{Command, Stdio};

const SCRIPT: &str = "scripts/watch-command.mjs";
const HELD_ENV: &str = "IQLEB_HEAVY_HELD";

pub(super) fn run_holding_it(repo_root: &Path, args: &[String]) -> Result<Option<i32>, String> {
    let script = repo_root.join(SCRIPT);
    if std::env::var_os(HELD_ENV).is_some() || !script.is_file() {
        return Ok(None);
    }
    let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    let status = Command::new("node")
        .arg(script)
        .args(["--hold", "--name", "preflight", "--"])
        .arg(cargo)
        .args(["xtask", "preflight"])
        .args(args)
        .stdin(Stdio::null())
        .status()
        .map_err(|e| format!("cannot start node to take the build slot: {e}"))?;
    Ok(Some(status.code().unwrap_or(1)))
}
