use std::path::Path;
use std::process::Command;

use super::*;

pub(super) fn local_msrv_check(repo_root: &Path) -> MsrvPlan {
    let floor = match declared_msrv(repo_root) {
        Ok(floor) => floor,
        Err(error) => return MsrvPlan::Fail(error),
    };
    let probe = rustup_probe(&floor);
    let result = Command::new(probe.program)
        .current_dir(repo_root)
        .args(&probe.args)
        .env(probe.env_key, probe.env_value)
        .output()
        .map(|output| output.status.success())
        .map_err(|error| format!("failed to probe toolchain {floor} with `rustup which`: {error}"));
    msrv_plan_from_probe(&floor, result)
}

pub(super) fn rustup_probe(floor: &str) -> RustupProbe {
    RustupProbe {
        program: "rustup",
        args: vec![
            "which".to_string(),
            "--toolchain".to_string(),
            floor.to_string(),
            "cargo".to_string(),
        ],
        env_key: "RUSTUP_AUTO_INSTALL",
        env_value: "0",
    }
}

pub(super) fn declared_msrv(repo_root: &Path) -> Result<String, String> {
    let manifest = std::fs::read_to_string(repo_root.join("Cargo.toml"))
        .map_err(|error| format!("could not read the root Cargo.toml: {error}"))?;
    let mut in_workspace_package = false;
    for line in manifest.lines() {
        if line.starts_with('[') {
            in_workspace_package = line.trim() == "[workspace.package]";
            continue;
        }
        if in_workspace_package {
            if let Some(value) = line.strip_prefix("rust-version") {
                return Ok(value
                    .trim_start_matches([' ', '='])
                    .trim()
                    .trim_matches('"')
                    .to_string());
            }
        }
    }
    Err("the root Cargo.toml declares no rust-version in [workspace.package]".to_string())
}

pub(super) fn msrv_plan_for_toolchain(floor: &str, available: bool) -> MsrvPlan {
    if available {
        MsrvPlan::Run(MsrvCommand {
            program: "cargo",
            args: vec![
                format!("+{floor}"),
                "check".to_string(),
                "--workspace".to_string(),
                "--locked".to_string(),
                "--all-targets".to_string(),
            ],
            env_key: "RUSTUP_AUTO_INSTALL",
            env_value: "0",
        })
    } else {
        MsrvPlan::Skip(format!(
            "toolchain {floor} is unavailable; install it explicitly with \
             `rustup toolchain install {floor}` and rerun with `--msrv`"
        ))
    }
}

pub(super) fn msrv_plan_from_probe(floor: &str, probe: Result<bool, String>) -> MsrvPlan {
    match probe {
        Ok(available) => msrv_plan_for_toolchain(floor, available),
        Err(error) => MsrvPlan::Fail(error),
    }
}

pub(super) fn run_msrv_command(repo_root: &Path, command: &MsrvCommand) -> Result<(), String> {
    let args: Vec<&str> = command.args.iter().map(String::as_str).collect();
    run_command_with_env(
        repo_root,
        command.program,
        &args,
        &[(command.env_key, command.env_value)],
    )
}
