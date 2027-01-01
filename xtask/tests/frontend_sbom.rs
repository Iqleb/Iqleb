use std::path::Path;
use std::process::{Command, Output, Stdio};

use crate::common::write;

const PNPM_LOCK: &str = include_str!("common/pnpm-lock.txt");

fn checkout() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    write(&dir.path().join("pnpm-lock.yaml"), PNPM_LOCK);
    write(
        &dir.path().join("package.json"),
        "{\"name\":\"iqleb\",\"version\":\"0.1.0\"}",
    );
    dir
}

fn install(root: &Path, dir: &str, name: &str, license: &str) {
    write(
        &root
            .join("node_modules/.pnpm")
            .join(dir)
            .join("node_modules")
            .join(name)
            .join("package.json"),
        &format!("{{\"name\":\"{name}\",\"license\":{license}}}"),
    );
}

fn sbom(root: &Path, extra: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_xtask"))
        .arg("frontend-sbom")
        .arg("--root")
        .arg(root)
        .args(extra)
        .stdin(Stdio::null())
        .output()
        .unwrap()
}

fn document(root: &Path) -> serde_json::Value {
    let output = sbom(root, &[]);
    assert!(output.status.success());
    serde_json::from_slice(&output.stdout).unwrap()
}

#[test]
fn only_the_production_closure_is_listed_sorted_with_purls() {
    let dir = checkout();
    let bom = document(dir.path());
    let purls: Vec<&str> = bom["components"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["purl"].as_str().unwrap())
        .collect();
    assert_eq!(
        purls,
        [
            "pkg:npm/%40scope/web@1.0.0",
            "pkg:npm/helper@0.5.0",
            "pkg:npm/lib_a@2.0.0",
        ]
    );
}

#[test]
fn the_document_has_the_cyclonedx_1_3_required_fields() {
    let dir = checkout();
    let bom = document(dir.path());
    assert_eq!(bom["bomFormat"], "CycloneDX");
    assert_eq!(bom["specVersion"], "1.3");
    assert_eq!(bom["version"], 1);
    assert!(bom["serialNumber"]
        .as_str()
        .unwrap()
        .starts_with("urn:uuid:"));
    assert_eq!(bom["metadata"]["component"]["type"], "application");
    assert_eq!(bom["metadata"]["component"]["name"], "iqleb");
    assert_eq!(bom["metadata"]["component"]["version"], "0.1.0");
    assert!(bom["metadata"].get("timestamp").is_none());
    let web = &bom["components"][0];
    assert_eq!(web["type"], "library");
    assert_eq!(web["group"], "@scope");
    assert_eq!(web["name"], "web");
    assert_eq!(web["bom-ref"], web["purl"]);
}

#[test]
fn bytes_repeat_and_the_serial_follows_the_lockfile() {
    let dir = checkout();
    let first = sbom(dir.path(), &[]).stdout;
    assert_eq!(first, sbom(dir.path(), &[]).stdout);
    let serial = document(dir.path())["serialNumber"].clone();
    write(
        &dir.path().join("pnpm-lock.yaml"),
        &format!("{PNPM_LOCK}\n"),
    );
    assert_ne!(serial, document(dir.path())["serialNumber"]);
}

#[test]
fn licences_come_from_installed_packages_and_default_to_noassertion() {
    let dir = checkout();
    assert_eq!(
        document(dir.path())["components"][1]["licenses"][0]["license"]["name"],
        "NOASSERTION"
    );
    install(dir.path(), "helper@0.5.0", "helper", "\"MIT\"");
    install(
        dir.path(),
        "lib_a@2.0.0_peer@1.0.0",
        "lib_a",
        "{\"type\":\"ISC\"}",
    );
    install(
        dir.path(),
        "@scope+web@1.0.0",
        "@scope/web",
        "\"MIT OR Apache-2.0\"",
    );
    let bom = document(dir.path());
    assert_eq!(
        bom["components"][0]["licenses"][0]["expression"],
        "MIT OR Apache-2.0"
    );
    assert_eq!(
        bom["components"][1]["licenses"][0]["license"]["name"],
        "MIT"
    );
    assert_eq!(
        bom["components"][2]["licenses"][0]["license"]["name"],
        "ISC"
    );
}

#[test]
fn out_writes_the_same_bytes_to_a_file() {
    let dir = checkout();
    let target = dir.path().join("iqleb-frontend.cdx.json");
    let output = sbom(dir.path(), &["--out", target.to_str().unwrap()]);
    assert!(output.status.success());
    assert!(output.stdout.is_empty());
    assert_eq!(
        std::fs::read(&target).unwrap(),
        sbom(dir.path(), &[]).stdout
    );
}

#[test]
fn a_missing_lockfile_is_refused() {
    let dir = checkout();
    std::fs::remove_file(dir.path().join("pnpm-lock.yaml")).unwrap();
    let output = sbom(dir.path(), &[]);
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("pnpm-lock.yaml"));
}
