use std::path::Path;
use std::process::{Command, Output, Stdio};

use crate::common::git::git;
use crate::common::{preflight_steps, stderr, stdout};

fn checkout_with(files: &[(&str, &str)]) -> tempfile::TempDir {
    let checkout = tempfile::tempdir().unwrap();
    let root = checkout.path();
    git(root, &["init", "-q", "-b", "main"]);
    std::fs::write(root.join("seed"), "seed").unwrap();
    git(root, &["add", "seed"]);
    git(root, &["commit", "-q", "-m", "seed"]);
    for (name, text) in files {
        let file = root.join(name);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, text).unwrap();
        git(root, &["add", name]);
    }
    checkout
}

fn preflight(checkout: &Path, run: &[&str], path: Option<&Path>) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_xtask"));
    command
        .current_dir(checkout)
        .env("CARGO_MANIFEST_DIR", checkout.join("xtask"))
        .env("IQLEB_PREFLIGHT_MIN_FREE_GIB", "0")
        .env_remove("IQLEB_STAGED_INDEX")
        .env("CARGO_TARGET_DIR", checkout.join("target"))
        .args(["preflight", "--all-steps"]);
    if let Some(path) = path {
        command.env("PATH", path);
    }
    for step in preflight_steps("FULL_STEPS") {
        if !run.contains(&step.as_str()) {
            command.args(["--skip", &step]);
        }
    }
    command.stdin(Stdio::null()).output().expect("run xtask")
}

fn assert_stopped_before(step: &str, output: &Output, check: &str) {
    let text = stdout(output);
    assert!(!output.status.success(), "{text}");
    assert!(
        text.lines()
            .any(|line| line.starts_with(&format!("FAIL  {check}"))),
        "{text}"
    );
    let ran = format!("run   {step}");
    assert!(!text.lines().any(|line| line == ran), "{text}");
}

#[test]
fn a_missing_node_modules_folder_stops_the_run_before_the_build() {
    let checkout = checkout_with(&[("src/a.ts", "x")]);
    let output = preflight(checkout.path(), &["fmt", "typecheck"], None);
    assert_stopped_before("fmt", &output, "node-modules");
    assert!(
        stderr(&output).contains("pnpm install --frozen-lockfile"),
        "{}",
        stderr(&output)
    );
}

#[test]
fn a_node_modules_folder_lets_the_run_reach_the_build() {
    let checkout = checkout_with(&[("src/a.ts", "x")]);
    std::fs::create_dir(checkout.path().join("node_modules")).unwrap();
    let output = preflight(checkout.path(), &["fmt", "typecheck"], None);
    let text = stdout(&output);
    assert!(!text.contains("FAIL  node-modules"), "{text}");
    assert!(text.lines().any(|line| line == "run   fmt"), "{text}");
}

#[test]
fn skipping_every_node_step_skips_the_node_modules_check() {
    let checkout = checkout_with(&[("src/a.ts", "x")]);
    let output = preflight(checkout.path(), &["fmt"], None);
    let text = stdout(&output);
    assert!(!text.contains("node-modules"), "{text}");
    assert!(text.lines().any(|line| line == "run   fmt"), "{text}");
}

const COLD_MANIFEST: &str = "[package]\nname = \"iqleb\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n[dependencies]\nabsent-crate-xyz = \"=9.9.9\"\n";
const COLD_LOCK: &str = "version = 4\n\n[[package]]\nname = \"absent-crate-xyz\"\nversion = \"9.9.9\"\nsource = \"registry+https://github.com/rust-lang/crates.io-index\"\nchecksum = \"0000000000000000000000000000000000000000000000000000000000000000\"\n\n[[package]]\nname = \"iqleb\"\nversion = \"0.1.0\"\ndependencies = [\n \"absent-crate-xyz\",\n]\n";

#[test]
fn a_cold_cargo_cache_stops_the_run_and_names_cargo_fetch_not_stale_notices() {
    let checkout = checkout_with(&[
        ("Cargo.toml", COLD_MANIFEST),
        ("Cargo.lock", COLD_LOCK),
        ("src/lib.rs", ""),
    ]);
    let output = preflight(checkout.path(), &["fmt", "third-party-notices"], None);
    assert_stopped_before("fmt", &output, "third-party-notices");
    let errors = stderr(&output);
    assert!(errors.contains("cargo fetch --locked"), "{errors}");
    assert!(!errors.contains("is stale"), "{errors}");
}

#[cfg(unix)]
#[test]
fn a_refused_other_platform_step_stops_the_run_before_the_build() {
    let checkout = checkout_with(&[("Cargo.lock", "x")]);
    let bin = tempfile::tempdir().unwrap();
    let git = String::from_utf8(Command::new("which").arg("git").output().unwrap().stdout).unwrap();
    std::os::unix::fs::symlink(git.trim(), bin.path().join("git")).unwrap();
    let output = preflight(
        checkout.path(),
        &["fmt", "other-platform"],
        Some(bin.path()),
    );
    assert_stopped_before("fmt", &output, "other-platform");
}

#[test]
fn a_failing_fmt_step_stops_the_run_before_clippy() {
    let checkout = checkout_with(&[("src/lib.rs", "fn main(){}\n")]);
    let output = preflight(checkout.path(), &["fmt", "clippy"], None);
    assert_stopped_before("clippy", &output, "fmt");
}

#[test]
fn a_failing_test_registry_step_stops_the_run_before_clippy() {
    let checkout = checkout_with(&[]);
    let output = preflight(checkout.path(), &["clippy", "test-registry"], None);
    assert_stopped_before("clippy", &output, "test-registry");
}

#[test]
fn a_failing_conflict_markers_step_stops_the_run_before_clippy() {
    let checkout = checkout_with(&[]);
    let root = checkout.path();
    git(root, &["checkout", "-q", "-b", "feature"]);
    let script = root.join("scripts/ci/conflict-markers.mjs");
    std::fs::create_dir_all(script.parent().unwrap()).unwrap();
    std::fs::write(
        &script,
        include_str!("../../scripts/ci/conflict-markers.mjs"),
    )
    .unwrap();
    let conflicted = format!(
        "{} HEAD\nours\n{}\ntheirs\n{} other\n",
        "<".repeat(7),
        "=".repeat(7),
        ">".repeat(7),
    );
    std::fs::write(root.join("bad.txt"), conflicted).unwrap();
    git(root, &["add", "scripts/ci/conflict-markers.mjs", "bad.txt"]);
    git(root, &["commit", "-q", "-m", "conflict"]);
    let output = preflight(root, &["conflict-markers", "clippy"], None);
    assert_stopped_before("clippy", &output, "conflict-markers");
    assert!(
        stdout(&output).contains("bad.txt:1: conflict marker"),
        "{}",
        stdout(&output)
    );
}

fn assert_stopped_after_the_lints(output: &Output, failed: &str) {
    let text = stdout(output);
    assert!(!output.status.success(), "{failed}: {text}");
    assert!(
        text.lines()
            .any(|line| line.starts_with(&format!("FAIL  {failed}  ("))),
        "{failed}: {text}"
    );
    assert!(text.contains("=== preflight summary"), "{failed}: {text}");
    assert!(!text.contains("(--skip test)"), "{failed}: {text}");
    for step in ["ipc-contract", "node-script-tests"] {
        assert!(
            !text.lines().any(|line| line == format!("run   {step}")),
            "{failed}: {text}"
        );
    }
}

#[test]
fn a_failing_clippy_step_still_runs_clippy_features_and_stops_before_the_tests() {
    let checkout = checkout_with(&[("src/a.ts", "x")]);
    let output = preflight(
        checkout.path(),
        &[
            "clippy",
            "clippy-features",
            "ipc-contract",
            "node-script-tests",
        ],
        None,
    );
    assert_stopped_after_the_lints(&output, "clippy");
    assert_stopped_after_the_lints(&output, "clippy-features");
}

#[test]
fn one_failing_lint_step_stops_before_the_tests() {
    for step in ["clippy", "clippy-features", "api-surface"] {
        let checkout = checkout_with(&[("src/a.ts", "x")]);
        let run = [step, "ipc-contract", "node-script-tests"];
        let output = preflight(checkout.path(), &run, None);
        assert_stopped_after_the_lints(&output, step);
    }
}

#[test]
fn a_failing_clippy_step_stops_before_api_surface() {
    let checkout = checkout_with(&[("src/a.ts", "x")]);
    let output = preflight(checkout.path(), &["clippy", "api-surface"], None);
    assert_stopped_after_the_lints(&output, "clippy");
    let text = stdout(&output);
    assert!(!text.contains("run   api-surface"), "{text}");
}

#[test]
fn a_skipped_api_surface_step_comes_before_the_tests_and_lets_the_run_go_on() {
    let checkout = checkout_with(&[("src/a.ts", "x")]);
    let output = preflight(checkout.path(), &["node-script-tests"], None);
    let text = stdout(&output);
    let at = |line: &str| {
        text.find(line)
            .unwrap_or_else(|| panic!("missing {line}:\n{text}"))
    };
    assert!(
        at("skip  clippy-features") < at("skip  api-surface"),
        "{text}"
    );
    assert!(at("skip  api-surface") < at("(--skip test)"), "{text}");
    assert!(
        at("(--skip test)") < at("run   node-script-tests"),
        "{text}"
    );
}

#[test]
fn node_script_tests_runs_after_lanes_and_before_gui_smoke() {
    let checkout = checkout_with(&[("src/a.ts", "x")]);
    let output = preflight(checkout.path(), &["node-script-tests"], None);
    let text = stdout(&output);
    let lanes_done = text
        .find("=== node lane output ===")
        .unwrap_or_else(|| panic!("missing node lane footer:\n{text}"));
    let node_scripts = text
        .find("run   node-script-tests")
        .unwrap_or_else(|| panic!("missing node-script-tests run line:\n{text}"));
    let gui_smoke = text
        .find("skip  gui-smoke")
        .unwrap_or_else(|| panic!("missing gui-smoke line:\n{text}"));
    assert!(lanes_done < node_scripts, "{text}");
    assert!(node_scripts < gui_smoke, "{text}");
}

#[test]
fn node_script_tests_prints_the_selection_against_the_base_first() {
    let checkout = checkout_with(&[(
        "scripts/ci/node-suites.mjs",
        "console.error('selection', ...process.argv.slice(2)); process.exitCode = 1;",
    )]);
    let output = preflight(checkout.path(), &["node-script-tests"], None);
    let text = stderr(&output);
    let base = git(checkout.path(), &["rev-parse", "main"]);
    let selection = text
        .find(&format!("selection --base {base}"))
        .unwrap_or_else(|| panic!("missing selection:\n{text}"));
    let suites = text
        .find("classify-changes.test.mjs")
        .unwrap_or_else(|| panic!("missing suite run:\n{text}"));
    assert!(selection < suites, "{text}");
}
