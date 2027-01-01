use std::path::Path;
use std::process::{Command, Output, Stdio};

use crate::common::git::git;
use crate::common::{preflight_steps, stderr, stdout};

#[cfg(unix)]
fn ran_step(output: &Output, name: &str) -> bool {
    stdout(output).lines().any(|line| {
        line.strip_prefix("run   ")
            .and_then(|step| step.strip_prefix(name))
            .is_some_and(|rest| rest.is_empty() || rest.starts_with(" (threads: "))
    })
}

fn checkout() -> tempfile::TempDir {
    let checkout = tempfile::tempdir().unwrap();
    git(checkout.path(), &["init", "-q", "-b", "main"]);
    std::fs::write(checkout.path().join("seed"), "seed").unwrap();
    git(checkout.path(), &["add", "seed"]);
    git(checkout.path(), &["commit", "-q", "-m", "seed"]);
    checkout
}

fn preflight_command(checkout: &Path, profile: &str, run: &[&str]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_xtask"));
    command
        .current_dir(checkout)
        .env("CARGO_MANIFEST_DIR", checkout.join("xtask"))
        .env_remove("IQLEB_STAGED_INDEX")
        .env_remove("CARGO_TARGET_DIR")
        .args(["preflight", "--profile", profile])
        .stdin(Stdio::null());
    for step in preflight_steps(&format!("{}_STEPS", profile.to_uppercase())) {
        if !run.contains(&step.as_str()) {
            command.args(["--skip", &step]);
        }
    }
    command
}

fn preflight(checkout: &Path, profile: &str, run: &[&str], floor: &str) -> Output {
    preflight_command(checkout, profile, run)
        .env("IQLEB_PREFLIGHT_MIN_FREE_GIB", floor)
        .output()
        .expect("run xtask")
}

#[cfg(unix)]
fn preflight_with_df(
    checkout: &Path,
    run: &[&str],
    df_body: &str,
    extra: &[(&str, &str)],
) -> Output {
    let bin = checkout.join("stub-bin");
    std::fs::create_dir_all(&bin).unwrap();
    let df = bin.join("df");
    crate::common::write_executable(&df, format!("#!/bin/sh\n{df_body}\n"));
    let path = format!(
        "{}:{}",
        bin.display(),
        std::env::var("PATH").unwrap_or_default()
    );
    preflight_command(checkout, "full", run)
        .env("PATH", path)
        .env_remove("IQLEB_PREFLIGHT_MIN_FREE_GIB")
        .env_remove("RUST_TEST_THREADS")
        .env_remove("CARGO_INCREMENTAL")
        .envs(extra.iter().copied())
        .output()
        .expect("run xtask")
}

#[cfg(unix)]
fn df_calls(checkout: &Path) -> usize {
    std::fs::read_to_string(checkout.join("df-count"))
        .map(|text| text.trim().parse().unwrap())
        .unwrap_or(0)
}

#[cfg(unix)]
const COUNTING_DF_PREFIX: &str =
    "n=$(cat df-count 2>/dev/null || echo 0); n=$((n+1)); echo $n > df-count";
#[cfg(unix)]
const DF_HEADER: &str = "printf 'Filesystem 1024-blocks Used Available Capacity Mounted on\\n'";

#[cfg(unix)]
#[test]
fn a_disk_that_fills_between_the_start_and_the_test_stage_fails_as_a_disk_step() {
    let root = checkout();
    let body = format!(
        "cd '{root}'\n{COUNTING_DF_PREFIX}\n{DF_HEADER}\nif [ $n -le 1 ]; then a=104857600; else a=1048576; fi\nprintf '/dev/x 200000000 1 %s 1%% /m\\n' $a",
        root = root.path().display()
    );
    let output = preflight_with_df(root.path(), &["test"], &body, &[]);
    assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
    assert!(
        stderr(&output).contains("disk failed: free disk 1 GiB is below 10 GiB"),
        "{}",
        stderr(&output)
    );
    assert!(
        stdout(&output).contains("FAIL  disk"),
        "{}",
        stdout(&output)
    );
    assert!(!ran_step(&output, "test"), "{}", stdout(&output));
    assert_eq!(df_calls(root.path()), 2);
}

#[cfg(unix)]
#[test]
fn a_hung_df_prints_unknown_continues_and_is_probed_once() {
    let root = checkout();
    let body = format!(
        "cd '{root}'\n{COUNTING_DF_PREFIX}\nsleep 30",
        root = root.path().display()
    );
    let output = preflight_with_df(
        root.path(),
        &["test"],
        &body,
        &[("IQLEB_PREFLIGHT_DF_TIMEOUT_MS", "2000")],
    );
    assert_eq!(
        stdout(&output).lines().next(),
        Some("free disk: unknown"),
        "{}",
        stdout(&output)
    );
    assert!(ran_step(&output, "test"), "{}", stdout(&output));
    assert!(!stderr(&output).contains("below"), "{}", stderr(&output));
    assert_eq!(df_calls(root.path()), 1);
}

#[cfg(unix)]
#[test]
fn a_test_thread_setting_in_the_environment_does_not_reach_the_nested_preflight() {
    let output = Command::new(std::env::current_exe().unwrap())
        .args([
            "preflight_disk::a_hung_df_prints_unknown_continues_and_is_probed_once",
            "--exact",
            "--test-threads",
            "1",
        ])
        .env("RUST_TEST_THREADS", "4")
        .stdin(Stdio::null())
        .output()
        .expect("rerun the test binary");
    assert!(output.status.success(), "{}", stdout(&output));
    assert!(
        stdout(&output).contains("test result: ok. 1 passed;"),
        "{}",
        stdout(&output)
    );
}

#[cfg(unix)]
fn incremental_seen_by_cargo(extra: &[(&str, &str)]) -> String {
    let root = checkout();
    let seen = root.path().join("incremental");
    std::fs::create_dir_all(root.path().join("stub-bin")).unwrap();
    crate::common::write_executable(
        &root.path().join("stub-bin").join("cargo"),
        format!(
            "#!/bin/sh\nprintf '%s' \"${{CARGO_INCREMENTAL-unset}}\" > '{}'\n",
            seen.display()
        ),
    );
    let body = format!("{DF_HEADER}\nprintf '/dev/x 200000000 1 104857600 1%% /m\\n'");
    preflight_with_df(root.path(), &["clippy"], &body, extra);
    std::fs::read_to_string(seen).unwrap()
}

#[cfg(unix)]
#[test]
fn the_cargo_steps_of_a_full_run_inherit_incremental_builds_off_or_the_callers_choice() {
    assert_eq!(incremental_seen_by_cargo(&[]), "0");
    assert_eq!(
        incremental_seen_by_cargo(&[("CARGO_INCREMENTAL", "1")]),
        "1"
    );
}

fn incremental_line(chosen: Option<&str>, profile: &str) -> Option<String> {
    let root = checkout();
    let mut command = preflight_command(root.path(), profile, &[]);
    command.env_remove("CARGO_INCREMENTAL");
    if let Some(value) = chosen {
        command.env("CARGO_INCREMENTAL", value);
    }
    let output = command.output().expect("run xtask");
    stdout(&output)
        .lines()
        .find(|line| line.starts_with("incremental builds: "))
        .map(String::from)
}

#[test]
fn a_full_run_turns_incremental_builds_off_unless_the_caller_chose() {
    assert_eq!(
        incremental_line(None, "full").as_deref(),
        Some("incremental builds: CARGO_INCREMENTAL=0 (set it to choose)")
    );
    assert_eq!(
        incremental_line(Some("1"), "full").as_deref(),
        Some("incremental builds: CARGO_INCREMENTAL=1 (set it to choose)")
    );
    assert_eq!(incremental_line(None, "fast"), None);
}

fn assert_refused_before_any_build(output: &Output) {
    assert_eq!(output.status.code(), Some(1), "{}", stderr(output));
    assert!(
        stderr(output).contains("free disk ") && stderr(output).contains("below 999999 GiB"),
        "{}",
        stderr(output)
    );
    assert!(
        stderr(output).contains("docs/contributing/workflow.md#low-disk"),
        "{}",
        stderr(output)
    );
    assert!(!stdout(output).contains("\nrun   "), "{}", stdout(output));
}

#[test]
fn the_free_disk_line_is_printed_first() {
    let root = checkout();
    let output = preflight(root.path(), "full", &["test"], "999999");
    let first = stdout(&output).lines().next().unwrap().to_string();
    assert!(
        first.starts_with("free disk: ") && first.contains(" GiB on "),
        "{first}"
    );
}

#[test]
fn a_planned_test_stage_is_refused_below_the_floor_before_any_build() {
    let root = checkout();
    assert_refused_before_any_build(&preflight(root.path(), "full", &["test"], "999999"));
}

#[test]
fn a_planned_clippy_stage_is_refused_even_when_test_is_skipped() {
    let root = checkout();
    assert_refused_before_any_build(&preflight(root.path(), "full", &["clippy"], "999999"));
}

#[test]
fn a_run_with_no_cargo_stage_is_not_checked() {
    let root = checkout();
    let output = preflight(root.path(), "full", &[], "999999");
    assert!(output.status.success(), "{}", stderr(&output));
    assert!(
        stdout(&output).starts_with("free disk: "),
        "{}",
        stdout(&output)
    );
}

#[test]
fn the_fast_profile_prints_the_line_and_never_refuses() {
    let root = checkout();
    let output = preflight(root.path(), "fast", &[], "999999");
    assert!(
        stdout(&output).starts_with("free disk: "),
        "{}",
        stdout(&output)
    );
    assert!(
        !stderr(&output).contains("below 999999 GiB"),
        "{}",
        stderr(&output)
    );
}

#[cfg(unix)]
#[test]
fn the_recheck_applies_only_to_the_test_stage_so_a_skipped_test_is_never_refused_late() {
    let root = checkout();
    let body = format!(
        "cd '{root}'\n{COUNTING_DF_PREFIX}\n{DF_HEADER}\nif [ $n -le 1 ]; then a=104857600; else a=1048576; fi\nprintf '/dev/x 200000000 1 %s 1%% /m\\n' $a",
        root = root.path().display()
    );
    let output = preflight_with_df(root.path(), &["clippy"], &body, &[]);
    assert!(
        stdout(&output).contains("run   clippy"),
        "{}",
        stdout(&output)
    );
    assert!(
        !stdout(&output).contains("FAIL  disk"),
        "{}",
        stdout(&output)
    );
    assert!(!stderr(&output).contains("below"), "{}", stderr(&output));
}
