use std::path::Path;
use std::process::{Command, Output, Stdio};

use crate::common::git::git;

fn xtask_from(checkout: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_xtask"))
        .current_dir(checkout)
        .env("CARGO_MANIFEST_DIR", checkout.join("xtask"))
        .args(args)
        .stdin(Stdio::null())
        .output()
        .expect("run xtask")
}

#[test]
fn a_generator_checks_the_checkout_that_invoked_it_not_the_one_that_built_it() {
    let checkout = tempfile::tempdir().unwrap();
    let generated = checkout.path().join("src/formats.generated.ts");
    std::fs::create_dir_all(generated.parent().unwrap()).unwrap();
    std::fs::write(&generated, "stale\n").unwrap();

    let output = xtask_from(checkout.path(), &["gen-frontend-formats", "--check"]);

    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        !output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stdout)
    );
    assert!(
        stderr.contains(&format!("{} has drifted", generated.display())),
        "{stderr}"
    );
}

#[test]
fn the_preflight_summary_names_the_invoking_checkout_and_its_head() {
    let checkout = tempfile::tempdir().unwrap();
    git(checkout.path(), &["init", "--quiet"]);
    git(
        checkout.path(),
        &["commit", "--quiet", "--allow-empty", "-m", "init"],
    );
    let head = git(checkout.path(), &["rev-parse", "HEAD"]);
    let mut args = vec!["preflight", "--profile", "fast"];
    for step in [
        "fmt",
        "clippy",
        "frontend-formats",
        "site-data",
        "agent-skills",
        "ipc-contract",
        "ipc-contract-tests",
        "agent-parity",
        "typecheck",
        "docs-lint",
        "conflict-markers",
        "test-hygiene",
        "alloc-lint",
        "module-graph",
        "registration",
    ] {
        args.extend(["--skip", step]);
    }

    let output = xtask_from(checkout.path(), &args);

    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(output.status.success(), "{stdout}");
    assert!(
        stdout.contains(&format!(
            "ROOT  {}\nHEAD  {head}\n",
            checkout.path().display()
        )),
        "{stdout}"
    );
}

#[test]
fn xtask_run_outside_cargo_refuses_instead_of_guessing_a_checkout() {
    let output = Command::new(env!("CARGO_BIN_EXE_xtask"))
        .env_remove("CARGO_MANIFEST_DIR")
        .args(["gen-frontend-formats", "--check"])
        .stdin(Stdio::null())
        .output()
        .expect("run xtask");

    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(!output.status.success(), "{stderr}");
    assert!(
        stderr.contains("run this through `cargo xtask`"),
        "{stderr}"
    );
}
