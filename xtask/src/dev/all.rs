use std::process::{Command, Stdio};

use super::*;

pub(super) fn all_cargo_args(release: bool) -> Vec<&'static str> {
    let mut cargo_args = vec![
        "build",
        "-p",
        "iqleb-cli",
        "-p",
        "iqleb",
        "-p",
        "iqleb-shell-ext",
    ];
    cargo_args.extend(BUILT_FRONTEND);
    if release {
        cargo_args.push("--release");
    }
    cargo_args
}

pub(crate) fn run_all(args: &[String]) -> Result<(), String> {
    let repo_root = crate::repo_root()?;
    let release = args.iter().any(|a| a == "--release");

    println!("== 1/3: Building frontend assets ==");
    let pnpm = pnpm_program();
    run_command(&repo_root, pnpm, &["build"])?;

    println!("== 2/3: Building all products (CLI, Desktop, Explorer) ==");
    run_command(&repo_root, "cargo", &all_cargo_args(release))?;

    println!("== 3/3: Verifying built products ==");
    let profile_dir = if release { "release" } else { "debug" };
    let cli_exe = if cfg!(windows) { "iqleb.exe" } else { "iqleb" };
    let cli_path = repo_root.join("target").join(profile_dir).join(cli_exe);
    if !cli_path.exists() {
        return Err(format!("CLI binary not found at {}", cli_path.display()));
    }
    let cli_status = Command::new(&cli_path)
        .arg("--version")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .status()
        .map_err(|e| format!("running {}: {e}", cli_path.display()))?;
    if !cli_status.success() {
        return Err(format!("CLI binary verification failed with {cli_status}"));
    }
    println!("  [OK] CLI: {}", cli_path.display());

    let app_path = repo_root.join("target").join(profile_dir).join(APP_EXE);
    if !app_path.exists() {
        return Err(format!(
            "Desktop binary not found at {}",
            app_path.display()
        ));
    }
    println!("  [OK] Desktop: {}", app_path.display());

    let stage_dir = repo_root.join("dist").join("iqleb-win11-dev");
    let staged_dll = stage_shell_extension(&repo_root, profile_dir, &stage_dir)?;
    if cfg!(windows) {
        let fixture = repo_root.join("data/test_datasets/images/sample.jpg");
        if fixture.exists() {
            let fixture_str = fixture.to_string_lossy();
            let staged_dll_str = staged_dll.to_string_lossy();
            let probe_status = Command::new("cargo")
                .current_dir(&repo_root)
                .args([
                    "run",
                    "-p",
                    "iqleb-shell-ext",
                    "--bin",
                    "iqleb-menu-probe",
                    "--",
                    "--in-proc",
                    "--dll",
                    &staged_dll_str,
                    &fixture_str,
                ])
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .status()
                .map_err(|e| format!("probing shell extension: {e}"))?;
            if !probe_status.success() {
                return Err(format!(
                    "Explorer shell-ext probe failed with {probe_status}"
                ));
            }
        }
    }
    println!("  [OK] Explorer: {}", staged_dll.display());

    println!("\nAll products (CLI, Desktop, Explorer) successfully built and verified.");
    Ok(())
}
