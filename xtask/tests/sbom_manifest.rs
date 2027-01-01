use std::path::Path;
use std::process::{Command, Output, Stdio};

use serde_json::{json, Value};

const SHA: &str = "0123456789abcdef0123456789abcdef01234567";
const VERSION: &str = env!("CARGO_PKG_VERSION");
const WINDOWS: &str = "x86_64-pc-windows-msvc";
const LINUX: &str = "x86_64-unknown-linux-gnu";
const MACOS_ARM64: &str = "aarch64-apple-darwin";
const MACOS_X64: &str = "x86_64-apple-darwin";

const SBOMS: [(&str, &str, Option<&str>); 10] = [
    ("iqleb-cli-windows-x64.cdx.json", "iqleb-cli", Some(WINDOWS)),
    ("iqleb-desktop-windows-x64.cdx.json", "iqleb", Some(WINDOWS)),
    (
        "iqleb-shell-ext-windows-x64.cdx.json",
        "iqleb-shell-ext",
        Some(WINDOWS),
    ),
    ("iqleb-frontend.cdx.json", "iqleb", None),
    ("iqleb-cli-linux-x64.cdx.json", "iqleb-cli", Some(LINUX)),
    ("iqleb-desktop-linux-x64.cdx.json", "iqleb", Some(LINUX)),
    (
        "iqleb-cli-macos-arm64.cdx.json",
        "iqleb-cli",
        Some(MACOS_ARM64),
    ),
    (
        "iqleb-desktop-macos-arm64.cdx.json",
        "iqleb",
        Some(MACOS_ARM64),
    ),
    ("iqleb-cli-macos-x64.cdx.json", "iqleb-cli", Some(MACOS_X64)),
    ("iqleb-desktop-macos-x64.cdx.json", "iqleb", Some(MACOS_X64)),
];

fn artifacts() -> [String; 7] {
    [
        format!("Iqleb_{VERSION}_x64-setup.exe"),
        "iqleb-windows-x64.zip".to_string(),
        "iqleb-cli-x64.exe".to_string(),
        format!("Iqleb_{VERSION}_amd64.deb"),
        "iqleb-cli-x64.tar.gz".to_string(),
        format!("Iqleb_{VERSION}_universal.dmg"),
        "iqleb-cli-macos-universal.tar.gz".to_string(),
    ]
}

fn bom(package: &str, version: &str, target: Option<&str>) -> String {
    let mut metadata = json!({ "component": { "name": package, "version": version } });
    if let Some(target) = target {
        metadata["properties"] =
            json!([{ "name": "cdx:rustc:sbom:target:triple", "value": target }]);
    }
    json!({ "metadata": metadata }).to_string()
}

fn release() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    for (name, package, target) in SBOMS {
        std::fs::write(dir.path().join(name), bom(package, VERSION, target)).unwrap();
    }
    for name in artifacts() {
        std::fs::write(dir.path().join(&name), &name).unwrap();
    }
    dir
}

fn run(dir: &Path, source_sha: &str, flags: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_xtask"))
        .args(["sbom-manifest", "--source-sha", source_sha, "--dir"])
        .arg(dir)
        .arg("--out")
        .arg(dir.join("iqleb-release-manifest.json"))
        .args(flags)
        .stdin(Stdio::null())
        .output()
        .unwrap()
}

fn refused(dir: &Path, flags: &[&str], expected: &str) {
    let output = run(dir, SHA, flags);
    let message = String::from_utf8_lossy(&output.stderr);
    assert!(!output.status.success(), "passed: {expected}");
    assert!(message.contains(expected), "{expected}: {message}");
    assert!(!dir.join("iqleb-release-manifest.json").exists());
}

fn manifest(dir: &Path, flags: &[&str]) -> Value {
    let output = run(dir, SHA, flags);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&std::fs::read(dir.join("iqleb-release-manifest.json")).unwrap())
        .unwrap()
}

fn covering<'a>(manifest: &'a Value, artifact: &str) -> Vec<&'a str> {
    manifest["artifacts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|entry| entry["name"] == artifact)
        .unwrap()["sboms"]
        .as_array()
        .unwrap()
        .iter()
        .map(|name| name.as_str().unwrap())
        .collect()
}

#[test]
fn it_records_the_source_version_hashes_and_sbom_identities() {
    let dir = release();
    let manifest = manifest(dir.path(), &[]);
    assert_eq!(manifest["sourceSha"], SHA);
    assert_eq!(manifest["appVersion"], VERSION);
    assert_eq!(manifest["artifacts"].as_array().unwrap().len(), 7);
    assert_eq!(manifest["sboms"].as_array().unwrap().len(), 10);
    let digest = manifest["artifacts"][1]["sha256"].as_str().unwrap();
    assert_eq!(digest.len(), 64);
    let desktop = &manifest["sboms"][5];
    assert_eq!(desktop["package"], "iqleb");
    assert_eq!(desktop["target"], LINUX);
    assert_eq!(desktop["features"], "default");
}

#[test]
fn each_artifact_names_only_the_components_it_carries() {
    let dir = release();
    let manifest = manifest(dir.path(), &[]);
    assert_eq!(
        covering(&manifest, "iqleb-windows-x64.zip"),
        [
            "iqleb-desktop-windows-x64.cdx.json",
            "iqleb-shell-ext-windows-x64.cdx.json",
            "iqleb-frontend.cdx.json",
        ]
    );
    assert_eq!(
        covering(&manifest, &format!("Iqleb_{VERSION}_amd64.deb")),
        [
            "iqleb-cli-linux-x64.cdx.json",
            "iqleb-desktop-linux-x64.cdx.json",
            "iqleb-frontend.cdx.json",
        ]
    );
    assert_eq!(
        covering(&manifest, &format!("Iqleb_{VERSION}_universal.dmg")),
        [
            "iqleb-cli-macos-arm64.cdx.json",
            "iqleb-cli-macos-x64.cdx.json",
            "iqleb-desktop-macos-arm64.cdx.json",
            "iqleb-desktop-macos-x64.cdx.json",
            "iqleb-frontend.cdx.json",
        ]
    );
    assert_eq!(
        covering(&manifest, "iqleb-cli-macos-universal.tar.gz"),
        [
            "iqleb-cli-macos-arm64.cdx.json",
            "iqleb-cli-macos-x64.cdx.json",
        ]
    );
}

#[test]
fn an_appimage_is_mapped_when_present() {
    let dir = release();
    let name = format!("Iqleb_{VERSION}_amd64.AppImage");
    std::fs::write(dir.path().join(&name), "x").unwrap();
    assert_eq!(covering(&manifest(dir.path(), &[]), &name).len(), 2);
}

#[test]
fn a_missing_deliverable_or_sbom_is_named() {
    for name in artifacts()
        .iter()
        .map(String::as_str)
        .chain(SBOMS.map(|(name, _, _)| name))
    {
        let dir = release();
        std::fs::remove_file(dir.path().join(name)).unwrap();
        refused(dir.path(), &[], name);
    }
}

#[test]
fn a_file_without_a_mapping_is_refused() {
    let dir = release();
    std::fs::write(dir.path().join("iqleb-sbom.cdx.json"), "{}").unwrap();
    refused(dir.path(), &[], "no SBOM mapping for: iqleb-sbom.cdx.json");
}

#[test]
fn an_sbom_copied_under_the_wrong_name_is_refused() {
    for (wrong, expected) in [
        (bom("iqleb-cli", VERSION, Some(LINUX)), "package"),
        (bom("iqleb", "9.9.9", Some(LINUX)), "version"),
        (bom("iqleb", VERSION, Some(WINDOWS)), "target"),
        (bom("iqleb", VERSION, None), "target is absent"),
    ] {
        let dir = release();
        std::fs::write(dir.path().join("iqleb-desktop-linux-x64.cdx.json"), wrong).unwrap();
        refused(dir.path(), &[], expected);
    }
}

#[test]
fn a_short_source_commit_is_refused() {
    let dir = release();
    assert!(!run(dir.path(), "0123456", &[]).status.success());
}

fn is_macos(name: &str) -> bool {
    name.contains("-macos-") || name.ends_with("_universal.dmg")
}

#[test]
fn a_release_without_macos_records_only_the_windows_and_linux_files() {
    let dir = release();
    for name in artifacts()
        .iter()
        .map(String::as_str)
        .chain(SBOMS.map(|(name, _, _)| name))
        .filter(|name| is_macos(name))
    {
        std::fs::remove_file(dir.path().join(name)).unwrap();
    }
    let manifest = manifest(dir.path(), &["--without-macos"]);
    assert_eq!(manifest["artifacts"].as_array().unwrap().len(), 5);
    assert_eq!(manifest["sboms"].as_array().unwrap().len(), 6);
    assert!(!manifest.to_string().contains("macos"));
}

#[test]
fn a_macos_file_in_a_release_without_macos_is_refused() {
    let dir = release();
    refused(dir.path(), &["--without-macos"], "no SBOM mapping for: ");
}
