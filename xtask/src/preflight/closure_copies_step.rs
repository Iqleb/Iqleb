use std::path::Path;
use std::process::{Command, Stdio};

use super::exec::{exit_result, run_command, run_step};
use super::steps::heavy_test_pass_args;
use super::StepResult;

pub(super) const STEP: &str = "closure-copies";
pub(super) const TARGET: &str = "integration";
pub(super) const MAX_FUNCTIONS: &str = "29";
pub(super) const NOT_BUILT: &str = "the test step built no iqleb-core integration binary";
const PACKAGE: &str = "#iqleb-core@";

pub(super) fn host_skip(windows_host: bool) -> Option<String> {
    windows_host.then(|| {
        "not on a Windows host: its test executables keep their symbol names in a PDB, \
         which the check does not read"
            .to_string()
    })
}

pub(super) fn locate_args() -> Vec<&'static str> {
    let mut args = heavy_test_pass_args(&[TARGET]);
    args.push("--message-format=json");
    args
}

pub(super) fn executable(messages: &str) -> Option<String> {
    messages
        .lines()
        .filter_map(|line| serde_json::from_str::<serde_json::Value>(line).ok())
        .filter(|message| {
            message["target"]["name"] == TARGET
                && message["package_id"]
                    .as_str()
                    .is_some_and(|id| id.contains(PACKAGE))
        })
        .find_map(|message| message["executable"].as_str().map(str::to_string))
}

pub(super) fn check_args(binary: &str) -> [&str; 5] {
    [
        "scripts/ci/closure-copies.mjs",
        "--binary",
        binary,
        "--max",
        MAX_FUNCTIONS,
    ]
}

pub(super) fn run(repo_root: &Path) -> Result<(), String> {
    let args = locate_args();
    let located = Command::new("cargo")
        .current_dir(repo_root)
        .args(&args)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("failed to run `cargo {}`: {e}", args.join(" ")))?;
    eprint!("{}", String::from_utf8_lossy(&located.stderr));
    exit_result("cargo", &args, located.status)?;
    let binary = executable(&String::from_utf8_lossy(&located.stdout)).ok_or_else(|| {
        format!(
            "`cargo {}` named no iqleb-core {TARGET} executable",
            args.join(" ")
        )
    })?;
    run_command(repo_root, "node", &check_args(&binary))
}

pub(super) fn after_pass(
    targets: &[&str],
    checked: &mut Vec<StepResult>,
    skip: Option<String>,
    check: impl FnOnce() -> Result<(), String>,
) {
    if targets.contains(&TARGET) {
        run_step(checked, STEP, skip, check);
    }
}

pub(super) fn around_test(
    results: &mut Vec<StepResult>,
    skip: Option<String>,
    test: impl FnOnce(&mut Vec<StepResult>, &mut dyn FnMut(&[&str])),
    check: impl Fn() -> Result<(), String>,
) {
    let mut checked = Vec::new();
    test(results, &mut |targets| {
        after_pass(targets, &mut checked, skip.clone(), &check)
    });
    record(results, checked, skip);
}

pub(super) fn record(
    results: &mut Vec<StepResult>,
    mut checked: Vec<StepResult>,
    skip: Option<String>,
) {
    if checked.is_empty() {
        let reason = skip.unwrap_or_else(|| NOT_BUILT.to_string());
        run_step(&mut checked, STEP, Some(reason), || Ok(()));
    }
    results.append(&mut checked);
}
