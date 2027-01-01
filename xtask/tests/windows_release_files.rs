use std::process::Output;

use crate::common::xtask;

fn verify_release(names: &[&str]) -> Output {
    let dir = tempfile::tempdir().unwrap();
    for name in names {
        std::fs::write(dir.path().join(name), name).unwrap();
    }
    let root = dir.path().to_str().unwrap();
    let sums = dir.path().join("SHA256SUMS");
    let sums = sums.to_str().unwrap();
    let written = xtask(&["sha256sums", "--dir", root, "--out", sums]);
    assert!(
        written.status.success(),
        "{}",
        String::from_utf8_lossy(&written.stderr)
    );
    xtask(&[
        "verify-checksums",
        "--dir",
        root,
        "--out",
        sums,
        "--expect",
        "Iqleb_*_x64-setup.exe",
        "--expect",
        "iqleb-windows-x64.zip",
        "--expect",
        "iqleb-cli-x64.exe",
    ])
}

#[test]
fn the_three_windows_deliverables_verify_with_the_installer_expected() {
    let output = verify_release(&[
        "Iqleb_0.1.0_x64-setup.exe",
        "iqleb-windows-x64.zip",
        "iqleb-cli-x64.exe",
    ]);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn a_release_without_the_installer_fails_naming_its_pattern() {
    let output = verify_release(&["iqleb-windows-x64.zip", "iqleb-cli-x64.exe"]);
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("Iqleb_*_x64-setup.exe"));
}

fn release_workflow() -> String {
    std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../.github/workflows/release.yml"),
    )
    .unwrap()
}

fn step(workflow: &str, name: &str) -> usize {
    workflow
        .find(&format!("- name: {name}"))
        .unwrap_or_else(|| panic!("no step {name} in release.yml"))
}

#[test]
fn the_installer_is_bundled_from_the_signed_files() {
    let workflow = release_workflow();
    let bundle = step(&workflow, "Build the NSIS installer");
    let sign_installer = step(&workflow, "Sign the installer");
    assert!(
        step(
            &workflow,
            "Sign iqleb-app.exe, iqleb.exe, and iqleb_shell_ext.dll"
        ) < bundle
    );
    assert!(step(&workflow, "Sign the sparse package") < bundle);
    assert!(bundle < sign_installer);
    let body = &workflow[bundle..sign_installer];
    assert!(body.contains("pnpm tauri bundle --bundles nsis"));
    assert!(!body.contains("tauri build"));
}

#[test]
fn the_signature_check_covers_the_files_the_installer_carries() {
    let workflow = release_workflow();
    let verify = &workflow[step(
        &workflow,
        "Verify Authenticode signatures on the shipped files",
    )..];
    let verify = &verify[..verify.find("\n      - ").unwrap()];
    for file in ["iqleb.exe", "iqleb_shell_ext.dll", "iqleb-sparse.msix"] {
        assert!(
            verify.contains(&format!("target/installer-files/{file}")),
            "{file}"
        );
    }
}

#[test]
fn the_windows_release_build_keeps_its_rustc_command_short() {
    let workflow = release_workflow();
    let build = &workflow[step(
        &workflow,
        "Build iqleb-app.exe, iqleb.exe (CLI), and iqleb_shell_ext.dll (release)",
    )..];
    let build = &build[..build.find("\n      - ").unwrap()];
    assert!(build.contains("cargo auditable build --release"));
    let folder = build
        .lines()
        .find_map(|line| line.trim().strip_prefix("CARGO_BUILD_BUILD_DIR: "))
        .expect("the Windows release build sets no short build folder");
    assert_eq!(folder, r"C:\b");
}
