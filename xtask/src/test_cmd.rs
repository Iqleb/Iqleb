use std::process::{Command, Stdio};

use crate::preflight::FULL_TEST_ARGS;

#[cfg(test)]
mod tests;

pub(crate) fn cargo_args(args: &[String]) -> Result<Vec<String>, String> {
    let harness = args
        .iter()
        .position(|arg| arg == "--")
        .unwrap_or(args.len());
    if args.len() <= harness + 1 && !args.iter().any(|arg| arg == "--no-run") {
        return Err(
            "cargo xtask test needs `--no-run` or at least one argument after `--` (a test \
             filter), so it never runs every test binary\nusage: cargo xtask test \
             [<cargo test args>...]"
                .to_string(),
        );
    }
    let repeated = |arg: &String| FULL_TEST_ARGS[1..4].contains(&arg.as_str());
    Ok(FULL_TEST_ARGS
        .iter()
        .map(|arg| arg.to_string())
        .chain(args[..harness].iter().filter(|arg| !repeated(arg)).cloned())
        .chain(args[harness..].iter().cloned())
        .collect())
}

pub(crate) fn run(args: &[String]) -> Result<(), String> {
    let cargo_args = cargo_args(args)?;
    let status = Command::new("cargo")
        .args(&cargo_args)
        .stdin(Stdio::null())
        .status()
        .map_err(|e| format!("failed to execute cargo: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!(
            "cargo {} exited with {status}",
            cargo_args.join(" ")
        ))
    }
}
