use std::path::Path;
use std::process::{Command, Stdio};

use super::*;

pub(super) fn cargo_step(dir: &Path, target: &Path, step: &Step) -> Outcome {
    if step.name == TEST_HYGIENE_STEP {
        return run_program("node", dir, &step.args, "");
    }
    if step.name == FMT_STEP {
        return fmt_packages(&|args| run_cargo(dir, target, args));
    }
    prebuild_then_test(step, &|args| run_cargo(dir, target, args))
}

pub(super) fn prebuild_then_test(step: &Step, run: &dyn Fn(&[String]) -> Outcome) -> Outcome {
    for pass in prebuild_passes(&step.args) {
        let built = run(&pass);
        if !built.ok {
            return built;
        }
    }
    with_retry(step, run)
}

pub(super) fn record_build_jobs(jobs: Option<usize>) {
    if let Some(jobs) = jobs {
        BUILD_JOBS.get_or_init(|| jobs);
        eprintln!("build jobs: {jobs} (one per 6 GiB of memory; set CARGO_BUILD_JOBS to choose)");
    }
}

pub(super) fn fmt_packages(run: &dyn Fn(&[String]) -> Outcome) -> Outcome {
    let mut all = Outcome {
        ok: true,
        output: String::new(),
    };
    for package in FMT_PACKAGES {
        let one = run(&owned(&fmt_check_args(package)));
        all.ok &= one.ok;
        all.output.push_str(&one.output);
    }
    all
}

pub(super) fn with_retry(step: &Step, run: &dyn Fn(&[String]) -> Outcome) -> Outcome {
    with_retry_to(step, run, &mut std::io::stderr())
}

pub(super) fn with_retry_to(
    step: &Step,
    run: &dyn Fn(&[String]) -> Outcome,
    log: &mut dyn std::io::Write,
) -> Outcome {
    let first = run(&step.args);
    if first.ok || !step.retry {
        return first;
    }
    let ids = failed_test_ids(&first.output);
    if ids.is_empty() || unnamed_failures(&first.output) {
        return first;
    }
    let second = run(&retry_args(&step.args, &ids));
    if second.ok && !ids.iter().all(|id| passed_on_retry(&second.output, id)) {
        return first;
    }
    if second.ok {
        let _ = log.write_all(flaky_report(&ids, &first.output).as_bytes());
    }
    second
}

pub(super) fn flaky_report(ids: &[&str], first_output: &str) -> String {
    let mut report = format!("flaky: passed on the second run: {}\n", ids.join(", "));
    report.push_str("flaky: first run failure output:\n");
    let mut inside = false;
    for line in first_output.lines() {
        if line.starts_with("---- ") {
            inside = true;
        } else if line == "failures:" {
            inside = false;
        }
        if inside {
            report.push_str(line);
            report.push('\n');
        }
    }
    report
}

pub(super) fn retry_args(args: &[String], ids: &[&str]) -> Vec<String> {
    let cut = args
        .iter()
        .position(|arg| arg == "--")
        .unwrap_or(args.len());
    let mut retry = args[..cut].to_vec();
    retry.push("--".to_string());
    retry.extend(ids.iter().map(|id| id.to_string()));
    retry.push("--exact".to_string());
    retry
}

pub(super) fn failed_test_ids(output: &str) -> Vec<&str> {
    output
        .lines()
        .filter_map(|line| line.strip_prefix("test ")?.strip_suffix(" ... FAILED"))
        .map(|id| id.strip_suffix(" - should panic").unwrap_or(id))
        .collect()
}

pub(super) fn passed_on_retry(output: &str, id: &str) -> bool {
    let named = |ending: &str| {
        output
            .lines()
            .filter_map(|line| line.strip_prefix("test ")?.strip_suffix(ending))
            .any(|name| name.strip_suffix(" - should panic").unwrap_or(name) == id)
    };
    named(" ... ok") && !named(" ... FAILED")
}

pub(super) fn result_total(output: &str, outcome: &str) -> usize {
    output
        .lines()
        .filter_map(|line| line.strip_prefix("test result: "))
        .flat_map(|result| result.split("; "))
        .filter_map(|part| {
            part.strip_suffix(outcome)?
                .rsplit(' ')
                .next()?
                .parse::<usize>()
                .ok()
        })
        .sum()
}

pub(super) fn unnamed_failures(output: &str) -> bool {
    let failed_binaries = output
        .lines()
        .filter(|line| line.starts_with("test result: FAILED"))
        .count();
    let rerun_lines = output
        .lines()
        .filter(|line| line.contains("test failed, to rerun pass"))
        .count();
    let abnormal_exit = output.lines().any(|line| {
        line.strip_prefix(CARGO_EXIT)
            .is_some_and(|code| code != "101")
    });
    let abnormal_binary = output.lines().any(|line| {
        line.trim_start()
            .starts_with("process didn't exit successfully:")
    });
    result_total(output, " failed") > failed_test_ids(output).len()
        || rerun_lines > failed_binaries
        || abnormal_exit
        || abnormal_binary
}

pub(super) fn cargo_command(dir: &Path, target: &Path, args: &[String]) -> Command {
    let mut command = Command::new("cargo");
    command
        .current_dir(dir)
        .env("CARGO_TARGET_DIR", target)
        .args(args)
        .stdin(Stdio::null());
    if let Some(jobs) = BUILD_JOBS.get() {
        command.env(crate::preflight::BUILD_JOBS_ENV, jobs.to_string());
    }
    if args.first().is_some_and(|arg| arg == "clippy") {
        if !args.iter().any(|arg| arg == "--") {
            command.arg("--");
        }
        command.arg("--cfg=iqleb_merge_check_tree");
    } else {
        command.env("RUSTC_WORKSPACE_WRAPPER", workspace_wrapper(target));
    }
    command
}

pub(super) fn run_cargo(dir: &Path, target: &Path, args: &[String]) -> Outcome {
    match cargo_command(dir, target, args).output() {
        Ok(output) => Outcome {
            ok: output.status.success(),
            output: format!(
                "{}{}{}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr),
                if output.status.success() {
                    String::new()
                } else {
                    format!(
                        "{CARGO_EXIT}{}\n",
                        output
                            .status
                            .code()
                            .map_or("none (killed by a signal)".to_string(), |code| code
                                .to_string())
                    )
                }
            ),
        },
        Err(error) => Outcome {
            ok: false,
            output: format!("failed to run cargo: {error}"),
        },
    }
}

pub(super) fn git(dir: &Path, args: &[&str]) -> Result<String, String> {
    git_with_env(dir, args, &[])
}

pub(super) fn rev_parse(repo: &Path, rev: &str) -> Result<String, String> {
    git(repo, &["rev-parse", "--verify", "--end-of-options", rev])
}

pub(super) fn git_with_env(
    dir: &Path,
    args: &[&str],
    env: &[(&str, &str)],
) -> Result<String, String> {
    let output = Command::new("git")
        .current_dir(dir)
        .args(args)
        .envs(env.iter().copied())
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("failed to run `git {}`: {e}", args.join(" ")))?;
    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
    } else {
        Err(format!(
            "`git {}` failed: {}",
            args.join(" "),
            String::from_utf8_lossy(&output.stderr).trim()
        ))
    }
}

pub(super) fn remove_stale_worktrees(repo: &Path, common: &Path) {
    let Ok(entries) = std::fs::read_dir(common) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let owner = name
            .strip_prefix(WORKTREE_PREFIX)
            .and_then(|rest| rest.split('-').next())
            .and_then(|pid| pid.parse::<u32>().ok());
        if owner.is_some_and(|pid| !pid_alive(pid)) {
            remove_worktree(repo, &entry.path());
        }
    }
}

pub(super) fn pid_alive(pid: u32) -> bool {
    if cfg!(target_os = "linux") {
        return Path::new(&format!("/proc/{pid}")).exists();
    }
    let filter = format!("PID eq {pid}");
    let pid_arg = pid.to_string();
    let (program, args): (&str, Vec<&str>) = if cfg!(windows) {
        ("tasklist", vec!["/FI", &filter, "/FO", "CSV", "/NH"])
    } else {
        ("ps", vec!["-p", &pid_arg])
    };
    Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .output()
        .map_or(true, |out| {
            if cfg!(windows) {
                String::from_utf8_lossy(&out.stdout).contains(&format!("\"{pid}\""))
            } else {
                out.status.success()
            }
        })
}

pub(super) fn remove_worktree(repo: &Path, dir: &Path) {
    let dir_arg = dir.to_string_lossy();
    let _ = git(repo, &["worktree", "remove", "--force", &dir_arg]);
    let _ = std::fs::remove_dir_all(dir);
    let _ = git(repo, &["worktree", "prune"]);
}

pub(super) fn prebuild_passes(args: &[String]) -> Vec<Vec<String>> {
    if !args.starts_with(&owned(FULL_TEST_ARGS)) {
        return Vec::new();
    }
    let cut = args
        .iter()
        .position(|arg| arg == "--")
        .unwrap_or(args.len());
    let chosen: Vec<&str> = args[..cut]
        .windows(2)
        .filter(|pair| pair[0] == "--test")
        .map(|pair| pair[1].as_str())
        .collect();
    HEAVY_TEST_PASSES
        .iter()
        .filter_map(|pass| {
            let targets: Vec<&'static str> = pass
                .iter()
                .copied()
                .filter(|target| chosen.is_empty() || chosen.contains(target))
                .collect();
            (!targets.is_empty()).then(|| owned(&heavy_test_pass_args(&targets)))
        })
        .collect()
}
