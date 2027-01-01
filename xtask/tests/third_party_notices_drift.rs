use std::path::Path;
use std::process::{Command, Output, Stdio};

use crate::common::write;

const MIT: &str = "MIT License\n\nCopyright (c) 2020 A Author\n\nPermission is hereby granted, free of charge, to any person obtaining a copy of this software.\n(c) You must retain this clause.\ncopyright license wraps onto this line.\n";

fn dependency(base: &Path, name: &str) {
    write(
        &base.join(format!("deps/{name}/Cargo.toml")),
        &format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2021\"\nlicense = \"MIT\"\n"),
    );
    write(&base.join(format!("deps/{name}/src/lib.rs")), "");
    write(&base.join(format!("deps/{name}/LICENSE-MIT")), MIT);
}

fn app_manifest(names: &[&str]) -> String {
    let dependencies: String = names
        .iter()
        .map(|name| format!("{name} = {{ path = \"../../deps/{name}\" }}\n"))
        .collect();
    format!(
        "[package]\nname = \"iqleb\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n[dependencies]\n{dependencies}"
    )
}

fn lock(root: &Path) {
    let status = Command::new("cargo")
        .current_dir(root)
        .args(["generate-lockfile", "--offline"])
        .stdin(Stdio::null())
        .status()
        .unwrap();
    assert!(status.success());
}

const PNPM_LOCK: &str = include_str!("common/pnpm-lock.txt");

fn frontend(root: &Path) {
    write(&root.join("pnpm-lock.yaml"), PNPM_LOCK);
    for (dir, name, version) in [
        ("@scope+web@1.0.0", "@scope/web", "1.0.0"),
        ("lib_a@2.0.0_peer@1.0.0", "lib_a", "2.0.0"),
        ("helper@0.5.0", "helper", "0.5.0"),
        ("dev_only@3.0.0", "dev_only", "3.0.0"),
    ] {
        let package = root
            .join("node_modules/.pnpm")
            .join(dir)
            .join("node_modules")
            .join(name);
        write(
            &package.join("package.json"),
            &format!("{{\"name\":\"{name}\",\"version\":\"{version}\",\"license\":\"MIT\"}}"),
        );
        write(&package.join("LICENSE"), MIT);
    }
}

fn fixture() -> (tempfile::TempDir, std::path::PathBuf) {
    let base = tempfile::tempdir().unwrap();
    let root = base.path().join("ws");
    write(
        &root.join("Cargo.toml"),
        "[workspace]\nresolver = \"2\"\nmembers = [\"app\"]\n",
    );
    write(&root.join("app/Cargo.toml"), &app_manifest(&["dep_a"]));
    write(&root.join("app/src/lib.rs"), "");
    dependency(base.path(), "dep_a");
    dependency(base.path(), "dep_b");
    write(&root.join("LICENSE"), "Iqleb licence text\n");
    write(
        &root.join("docs/legal/bundled-notices.md"),
        "## Adobe DNG\n\nNotice sentence.\n",
    );
    write(
        &root.join("core/fonts/Test-OFL.txt"),
        "Copyright 2013 Font Authors\nOFL text\n",
    );
    write(
        &root.join("public/licenses/Icons-MIT.txt"),
        "Icons licence\n",
    );
    frontend(&root);
    lock(&root);
    (base, root)
}

fn xtask(root: &Path, flag: Option<&str>) -> Output {
    Command::new(env!("CARGO_BIN_EXE_xtask"))
        .arg("gen-third-party-notices")
        .args(flag)
        .arg("--root")
        .arg(root)
        .stdin(Stdio::null())
        .output()
        .unwrap()
}

#[test]
fn generated_notices_list_each_package_with_its_text_and_copyright() {
    let (_base, root) = fixture();
    assert!(xtask(&root, None).status.success());
    let notices = std::fs::read_to_string(root.join("THIRD-PARTY-NOTICES.md")).unwrap();
    assert!(notices.contains("- `dep_a` 0.1.0: Copyright (c) 2020 A Author"));
    assert_eq!(notices.matches("Permission is hereby granted").count(), 2);
    assert!(notices
        .contains("(c) You must retain this clause.\ncopyright license wraps onto this line."));
    assert!(notices.contains("Notice sentence."));
    assert!(!root.join("public/licenses/THIRD-PARTY-NOTICES.md").exists());
    assert!(xtask(&root, Some("--check")).status.success());
}

#[test]
fn check_fails_when_the_lock_changes_without_regenerating() {
    let (_base, root) = fixture();
    assert!(xtask(&root, None).status.success());
    write(
        &root.join("app/Cargo.toml"),
        &app_manifest(&["dep_a", "dep_b"]),
    );
    lock(&root);
    let output = xtask(&root, Some("--check"));
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("stale") && stderr.contains("gen-third-party-notices"),
        "{stderr}"
    );
    assert!(xtask(&root, None).status.success());
    assert!(xtask(&root, Some("--check")).status.success());
}

#[test]
fn check_fails_when_the_committed_notices_are_edited() {
    let (_base, root) = fixture();
    assert!(xtask(&root, None).status.success());
    write(&root.join("THIRD-PARTY-NOTICES.md"), "edited\n");
    assert!(!xtask(&root, Some("--check")).status.success());
}

#[test]
fn frontend_section_lists_the_production_closure_and_skips_dev_packages() {
    let (_base, root) = fixture();
    assert!(xtask(&root, None).status.success());
    let notices = std::fs::read_to_string(root.join("THIRD-PARTY-NOTICES.md")).unwrap();
    let section = notices
        .split("## Frontend packages bundled")
        .nth(1)
        .unwrap();
    for listed in ["`@scope/web` 1.0.0", "`lib_a` 2.0.0", "`helper` 0.5.0"] {
        assert!(section.contains(listed), "{listed}");
    }
    assert!(!notices.contains("dev_only"));
    assert!(section.contains("Permission is hereby granted"));
}

#[test]
fn missing_node_modules_names_the_install_command() {
    let (_base, root) = fixture();
    std::fs::remove_dir_all(root.join("node_modules")).unwrap();
    let output = xtask(&root, None);
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("pnpm install"));
}

#[test]
fn check_without_node_modules_passes_on_a_matching_package_set() {
    let (_base, root) = fixture();
    assert!(xtask(&root, None).status.success());
    std::fs::remove_dir_all(root.join("node_modules")).unwrap();
    assert!(xtask(&root, Some("--check")).status.success());
}

#[test]
fn check_without_node_modules_fails_when_the_frontend_lock_drifts() {
    let (_base, root) = fixture();
    assert!(xtask(&root, None).status.success());
    std::fs::remove_dir_all(root.join("node_modules")).unwrap();
    let lock = std::fs::read_to_string(root.join("pnpm-lock.yaml")).unwrap();
    write(
        &root.join("pnpm-lock.yaml"),
        &lock.replace("helper: 0.5.0", "helper: 0.6.0"),
    );
    let output = xtask(&root, Some("--check"));
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("stale"));
}

#[test]
fn check_without_node_modules_still_fails_on_rust_drift() {
    let (_base, root) = fixture();
    assert!(xtask(&root, None).status.success());
    std::fs::remove_dir_all(root.join("node_modules")).unwrap();
    write(&root.join("LICENSE"), "changed licence text\n");
    assert!(!xtask(&root, Some("--check")).status.success());
}
