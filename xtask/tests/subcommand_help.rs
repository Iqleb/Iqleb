use std::process::{Command, Stdio};

const SUBCOMMANDS: [&str; 35] = [
    "bench",
    "gen-sparse-package",
    "gen-store-package",
    "stage-install-dir",
    "check-release-layout",
    "sha256sums",
    "sbom-files",
    "frontend-sbom",
    "sbom-manifest",
    "deny",
    "fuzz-smoke",
    "release-notes",
    "preflight",
    "test",
    "merge-check",
    "gen-linux-actions",
    "gen-macos-actions",
    "gen-frontend-formats",
    "gen-ipc-contract",
    "gen-site-data",
    "gen-test-registry",
    "verify-checksums",
    "gen-cli-docs",
    "gen-sample-images",
    "gen-agent-skills",
    "agent-parity",
    "alloc-lint",
    "api-surface",
    "lock-packages",
    "network-crates",
    "unused-deps",
    "unused-pub",
    "gen-third-party-notices",
    "agent-config-check",
    "independent-readers",
];

#[test]
fn every_subcommand_prints_its_usage_on_stdout_for_help_flags() {
    for subcommand in SUBCOMMANDS {
        for flag in ["--help", "-h"] {
            let output = Command::new(env!("CARGO_BIN_EXE_xtask"))
                .args([subcommand, flag])
                .stdin(Stdio::null())
                .output()
                .expect("run xtask");
            let stdout = String::from_utf8_lossy(&output.stdout);
            let stderr = String::from_utf8_lossy(&output.stderr);

            assert!(output.status.success(), "{subcommand} {flag}: {stderr}");
            assert!(
                stdout.contains(&format!("cargo xtask {subcommand}")),
                "{subcommand} {flag} usage: {stdout}"
            );
            assert!(stderr.is_empty(), "{subcommand} {flag}: {stderr}");
        }
    }
}

#[cfg(windows)]
#[test]
fn a_help_request_does_not_move_the_running_program_aside() {
    let checkout = tempfile::tempdir().unwrap();
    let folder = checkout.path().join("target").join("debug");
    std::fs::create_dir_all(&folder).unwrap();
    let exe = folder.join("xtask.exe");
    std::fs::copy(env!("CARGO_BIN_EXE_xtask"), &exe).unwrap();

    let output = Command::new(&exe)
        .args(["preflight", "--help"])
        .env("CARGO_MANIFEST_DIR", checkout.path().join("xtask"))
        .stdin(Stdio::null())
        .output()
        .expect("run the copy of xtask");

    assert!(output.status.success());
    let files: Vec<_> = std::fs::read_dir(&folder)
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    assert_eq!(files, ["xtask.exe"]);
}

#[test]
fn developer_commands_print_usage_without_mutating_the_checkout() {
    let root = std::env::temp_dir().join(format!("xtask-help-{}", std::process::id()));
    let marker = root.join("dist").join("marker");
    std::fs::create_dir_all(marker.parent().unwrap()).unwrap();
    std::fs::write(&marker, "keep").unwrap();
    for subcommand in ["clean", "build-all", "all", "explorer"] {
        for flag in ["--help", "-h"] {
            let output = Command::new(env!("CARGO_BIN_EXE_xtask"))
                .args([subcommand, flag])
                .env("CARGO_MANIFEST_DIR", root.join("xtask"))
                .current_dir(&root)
                .stdin(Stdio::null())
                .output()
                .expect("run xtask");
            let stdout = String::from_utf8_lossy(&output.stdout);
            let stderr = String::from_utf8_lossy(&output.stderr);

            assert!(output.status.success(), "{subcommand} {flag}: {stderr}");
            assert!(
                stdout.contains("usage: cargo xtask"),
                "{subcommand} {flag} usage: {stdout}"
            );
            assert!(stderr.is_empty(), "{subcommand} {flag}: {stderr}");
            assert!(marker.is_file(), "{subcommand} {flag} deleted dist");
        }
    }
    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn alloc_lint_help_names_the_rewrite_moves_flags() {
    let output = Command::new(env!("CARGO_BIN_EXE_xtask"))
        .args(["alloc-lint", "--help"])
        .stdin(Stdio::null())
        .output()
        .expect("run xtask");
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("--rewrite-moves"), "{stdout}");
}
