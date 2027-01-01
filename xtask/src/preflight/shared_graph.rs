use std::io::Write;
use std::process::Stdio;

use super::cargo_step::Cargo;
use super::exec::{cargo as run_cargo, exit_result, run_command};
use super::steps::FULL_TEST_ARGS;
use crate::independent_readers::{passed_count, CargoRun};

pub(super) const FUZZ_LIB_ARGS: &[&str] = &[
    "test",
    "--workspace",
    "--locked",
    "--features",
    "iqleb/ts-export,iqleb-core/fuzzing",
    "--test",
    "fuzz_conversions",
    "--no-run",
];
pub(super) const FUZZ_TARGETS_ARGS: &[&str] = &[
    "check",
    "--manifest-path",
    "core/fuzz/Cargo.toml",
    "--bins",
    "--locked",
    "--config",
];
const GENERATOR: &str = "gen-ipc-contract";

pub(super) fn dev_profile(manifest: &str) -> String {
    let mut dev = false;
    manifest
        .lines()
        .filter(|line| {
            if line.starts_with('[') {
                dev = line.starts_with("[profile.dev");
            }
            dev
        })
        .map(|line| format!("{line}\n"))
        .collect()
}

pub(super) fn fuzzing_build(cargo: Cargo) -> Result<(), String> {
    let manifest = std::fs::read_to_string(cargo.repo_root.join("Cargo.toml"))
        .map_err(|e| format!("failed to read Cargo.toml: {e}"))?;
    let profile = cargo.target_dir.join("fuzz-profile.toml");
    std::fs::create_dir_all(cargo.target_dir)
        .and_then(|()| std::fs::write(&profile, dev_profile(&manifest)))
        .map_err(|e| format!("failed to write {}: {e}", profile.display()))?;
    let profile = profile.to_string_lossy();
    let args = [FUZZ_TARGETS_ARGS, &[&profile]].concat();
    let dir = cargo.target_dir.to_string_lossy();
    cargo.run_check(&args, &[("CARGO_TARGET_DIR", &dir)])?;
    run_cargo(cargo.repo_root, FUZZ_LIB_ARGS)
}

pub(super) fn generator_args() -> Vec<&'static str> {
    let mut args = FULL_TEST_ARGS.to_vec();
    args.extend([
        "--test",
        "ipc_contract",
        "--no-run",
        "--message-format=json-render-diagnostics",
    ]);
    args
}

pub(super) fn generator(messages: &str) -> Option<String> {
    messages
        .lines()
        .filter_map(|line| serde_json::from_str::<serde_json::Value>(line).ok())
        .filter(|message| {
            message["target"]["name"] == GENERATOR && message["profile"]["test"] == false
        })
        .find_map(|message| message["executable"].as_str().map(str::to_string))
}

pub(super) fn ipc_contract(cargo: Cargo) -> Result<(), String> {
    let args = generator_args();
    let built = cargo
        .build(&args)
        .stderr(Stdio::inherit())
        .output()
        .map_err(|e| format!("failed to run `cargo {}`: {e}", args.join(" ")))?;
    exit_result("cargo", &args, built.status)?;
    let program = generator(&String::from_utf8_lossy(&built.stdout))
        .ok_or_else(|| format!("`cargo {}` built no {GENERATOR}", args.join(" ")))?;
    run_command(cargo.repo_root, &program, &["--check"])
}

pub(super) fn reader_args(args: &[String]) -> Vec<String> {
    let Some(target) = args.iter().position(|arg| arg == "--test") else {
        return args.to_vec();
    };
    FULL_TEST_ARGS
        .iter()
        .map(|arg| arg.to_string())
        .chain(
            args[target..]
                .iter()
                .filter(|arg| *arg != "--locked")
                .cloned(),
        )
        .collect()
}

pub(super) fn independent_readers(cargo: Cargo) -> Result<(), String> {
    let path = std::env::var_os("PATH").unwrap_or_default();
    crate::independent_readers::execute(&path, &mut std::io::stdout(), &mut |args| {
        let args = reader_args(args);
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        let output = cargo.build(&args).stderr(Stdio::inherit()).output()?;
        std::io::stdout().write_all(&output.stdout)?;
        Ok(CargoRun {
            success: output.status.success(),
            passed: passed_count(&String::from_utf8_lossy(&output.stdout)),
        })
    })
}
