use std::io::ErrorKind;
use std::path::Path;
use std::process::{Command, ExitStatus, Output, Stdio};
use std::time::Instant;

use super::step_timing::{elapsed_label, Timing};
use super::*;

pub(super) fn test_step_name(test_threads: Option<usize>) -> String {
    match test_threads {
        Some(threads) => format!("test (threads: {threads})"),
        None => "test".to_string(),
    }
}

pub(super) fn cargo_test_args(base_args: &[&str], test_threads: Option<usize>) -> Vec<String> {
    let mut args: Vec<String> = base_args.iter().map(|s| s.to_string()).collect();
    if let Some(threads) = test_threads {
        args.push("--".to_string());
        args.push("--test-threads".to_string());
        args.push(threads.to_string());
    }
    args
}

pub(super) fn run_heavy_passes(
    base_args: &[&str],
    mut build: impl FnMut(&[&str]) -> Result<(), String>,
    mut after_pass: impl FnMut(&[&str]),
) -> Result<(), String> {
    for targets in heavy_test_passes(base_args) {
        build(&heavy_test_pass_args(targets))?;
        after_pass(targets);
    }
    Ok(())
}

pub(super) fn run_cargo_test(
    repo_root: &Path,
    base_args: &[&str],
    test_threads: Option<usize>,
    build: impl FnMut(&[&str]) -> Result<(), String>,
    after_pass: impl FnMut(&[&str]),
) -> Result<Timing, String> {
    run_cargo_test_to(
        repo_root,
        base_args,
        test_threads,
        build,
        after_pass,
        || {
            let hosted = std::env::var("CI").is_ok_and(|ci| !ci.is_empty());
            let setting = std::env::var(test_lanes::LANES_ENV).ok();
            test_lanes::choose(base_args, setting.as_deref(), hosted, test_lanes::free_mib)
        },
        &mut std::io::stdout(),
    )
}

pub(super) fn run_cargo_test_to(
    repo_root: &Path,
    base_args: &[&str],
    test_threads: Option<usize>,
    build: impl FnMut(&[&str]) -> Result<(), String>,
    after_pass: impl FnMut(&[&str]),
    lanes: impl FnOnce() -> Result<Option<test_lanes::Lanes>, String>,
    out: &mut impl std::io::Write,
) -> Result<Timing, String> {
    #[cfg(windows)]
    {
        for profile in ["debug", "release"] {
            let exe = repo_root.join("target").join(profile).join("xtask.exe");
            if exe.exists() {
                let backup = repo_root
                    .join("target")
                    .join(profile)
                    .join("xtask.exe.running");
                let _ = std::fs::remove_file(&backup);
                let _ = std::fs::rename(&exe, &backup);
            }
        }
    }

    let prebuild = Instant::now();
    run_heavy_passes(base_args, build, after_pass)?;
    let prebuild_secs = prebuild.elapsed().as_secs_f64();
    if let Some(lanes) = lanes()? {
        return test_lanes::run(repo_root, &lanes, test_threads, out)
            .map(|timing| timing.after_prebuild(prebuild_secs));
    }
    let args = cargo_test_args(base_args, test_threads);
    let arg_strs: Vec<&str> = args.iter().map(String::as_str).collect();
    let threads = test_threads.map(|threads| threads.to_string());
    let envs: Vec<(&str, &str)> = threads
        .iter()
        .map(|threads| ("RUST_TEST_THREADS", threads.as_str()))
        .collect();
    failed_tests::run_collecting(repo_root, &arg_strs, &envs, out)
        .map(|timing| timing.after_prebuild(prebuild_secs))
}

impl StepResult {
    pub(super) fn untimed(name: impl Into<String>, outcome: Outcome) -> StepResult {
        StepResult {
            name: name.into(),
            outcome,
            elapsed_secs: 0.0,
            detail: Vec::new(),
            build_secs: None,
        }
    }
}

pub(super) fn run_step(
    results: &mut Vec<StepResult>,
    name: impl Into<String>,
    skip_reason: Option<String>,
    action: impl FnOnce() -> Result<(), String>,
) {
    run_timed_step(results, name, skip_reason, || {
        action().map(|()| Timing::default())
    });
}

pub(super) fn run_timed_step(
    results: &mut Vec<StepResult>,
    name: impl Into<String>,
    skip_reason: Option<String>,
    action: impl FnOnce() -> Result<Timing, String>,
) {
    let name = name.into();
    if let Some(reason) = skip_reason {
        println!("skip  {name}  ({reason})");
        results.push(StepResult::untimed(name, Outcome::Skip(reason)));
        return;
    }

    println!("run   {name}");
    let start = Instant::now();
    let (outcome, detail, build_secs) = match action() {
        Ok(timing) => (Outcome::Pass, timing.slowest_lines(), timing.build_secs()),
        Err(e) => {
            eprintln!("{name} failed: {e}");
            (Outcome::Fail, failed_tests::detail_lines(&e), None)
        }
    };
    let elapsed = start.elapsed().as_secs_f64();
    if matches!(outcome, Outcome::Pass) {
        println!("pass  {name}  ({})", elapsed_label(elapsed, build_secs));
        for line in &detail {
            println!("{line}");
        }
    } else {
        println!("FAIL  {name}  ({elapsed:.1}s)");
    }
    results.push(StepResult {
        name,
        outcome,
        elapsed_secs: elapsed,
        detail,
        build_secs,
    });
}

pub(super) fn cargo(repo_root: &Path, args: &[&str]) -> Result<(), String> {
    run_command(repo_root, "cargo", args)
}

pub(super) fn fmt_check(repo_root: &Path) -> Result<(), String> {
    let check = |package: &str| {
        let mut output = String::new();
        let checked = run_captured(&mut output, repo_root, "cargo", &fmt_check_args(package));
        if checked.is_err() {
            print!("{output}");
        }
        checked.err()
    };
    let failed: Vec<String> = std::thread::scope(|scope| {
        let checks: Vec<_> = FMT_PACKAGES
            .iter()
            .map(|package| scope.spawn(|| check(package)))
            .collect();
        checks
            .into_iter()
            .filter_map(|check| check.join().expect("fmt check panicked"))
            .collect()
    });
    if failed.is_empty() {
        Ok(())
    } else {
        Err(failed.join("; "))
    }
}

pub(super) fn pnpm(repo_root: &Path, args: &[&str]) -> Result<(), String> {
    run_command(repo_root, pnpm_program(), args)
}

pub(super) fn pnpm_script(repo_root: &Path, script: &str) -> Result<(), String> {
    pnpm_dependencies(repo_root)?;
    pnpm(repo_root, &[script])
}

pub(super) fn pnpm_dependencies(repo_root: &Path) -> Result<(), String> {
    if repo_root.join("node_modules").is_dir() {
        Ok(())
    } else {
        Err("node_modules is missing; run `pnpm install --frozen-lockfile`".to_string())
    }
}

pub(crate) fn pnpm_program() -> &'static str {
    if cfg!(windows) {
        "pnpm.cmd"
    } else {
        "pnpm"
    }
}

pub(super) fn probe_output(mut command: Command) -> Result<Option<Output>, String> {
    match command.stdin(Stdio::null()).output() {
        Ok(output) => Ok(Some(output)),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(format!(
            "could not start {}: {error}",
            command.get_program().to_string_lossy()
        )),
    }
}

pub(super) fn pnpm_available(repo_root: &Path, pnpm: &str) -> Result<bool, String> {
    if !repo_root.join("package.json").is_file() {
        return Ok(false);
    }
    let mut command = Command::new(pnpm);
    command.current_dir(repo_root).arg("--version");
    Ok(probe_output(command)?.is_some_and(|output| output.status.success()))
}

pub(super) fn typecheck_pnpm_skip(
    available: Result<bool, String>,
) -> Result<Option<String>, String> {
    available
        .map(|available| (!available).then(|| "no pnpm on PATH or no package.json".to_string()))
}

pub(super) fn node_script_test_args() -> Vec<&'static str> {
    let mut args = vec!["--test"];
    args.extend_from_slice(NODE_SCRIPT_TESTS);
    args
}

pub(super) fn run_command(repo_root: &Path, program: &str, args: &[&str]) -> Result<(), String> {
    run_command_with_env(repo_root, program, args, &[])
}

pub(super) fn run_captured(
    output: &mut String,
    repo_root: &Path,
    program: &str,
    args: &[&str],
) -> Result<(), String> {
    let captured = Command::new(program)
        .current_dir(repo_root)
        .args(args)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("failed to run `{program} {}`: {e}", args.join(" ")))?;
    output.push_str(&format!("$ {program} {}\n", args.join(" ")));
    output.push_str(&String::from_utf8_lossy(&captured.stdout));
    output.push_str(&String::from_utf8_lossy(&captured.stderr));
    exit_result(program, args, captured.status)
}

pub(super) fn run_command_with_env(
    repo_root: &Path,
    program: &str,
    args: &[&str],
    envs: &[(&str, &str)],
) -> Result<(), String> {
    let status = Command::new(program)
        .current_dir(repo_root)
        .args(args)
        .envs(envs.iter().copied())
        .stdin(Stdio::null())
        .status()
        .map_err(|e| format!("failed to run `{program} {}`: {e}", args.join(" ")))?;
    exit_result(program, args, status)
}

pub(super) fn exit_result(program: &str, args: &[&str], status: ExitStatus) -> Result<(), String> {
    if status.success() {
        Ok(())
    } else {
        Err(match status.code() {
            Some(code) => format!("`{program} {}` exited with code {code}", args.join(" ")),
            None => format!("`{program} {}` was terminated by a signal", args.join(" ")),
        })
    }
}
