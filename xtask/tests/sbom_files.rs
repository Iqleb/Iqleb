use std::process::Output;

use crate::common::xtask;

fn lines(output: &Output) -> Vec<String> {
    assert!(output.status.success());
    String::from_utf8(output.stdout.clone())
        .unwrap()
        .lines()
        .map(str::to_string)
        .collect()
}

#[test]
fn the_exact_file_set_is_one_file_per_component_and_target() {
    assert_eq!(
        lines(&xtask(&["sbom-files"])),
        [
            "iqleb-cli-windows-x64.cdx.json",
            "iqleb-desktop-windows-x64.cdx.json",
            "iqleb-shell-ext-windows-x64.cdx.json",
            "iqleb-frontend.cdx.json",
            "iqleb-cli-linux-x64.cdx.json",
            "iqleb-desktop-linux-x64.cdx.json",
            "iqleb-cli-macos-arm64.cdx.json",
            "iqleb-desktop-macos-arm64.cdx.json",
            "iqleb-cli-macos-x64.cdx.json",
            "iqleb-desktop-macos-x64.cdx.json",
        ]
    );
}

#[test]
fn each_job_lists_only_what_it_produces() {
    assert_eq!(
        lines(&xtask(&["sbom-files", "--job", "windows"])),
        [
            "iqleb-cli-windows-x64.cdx.json",
            "iqleb-desktop-windows-x64.cdx.json",
            "iqleb-shell-ext-windows-x64.cdx.json",
            "iqleb-frontend.cdx.json",
        ]
    );
    assert_eq!(
        lines(&xtask(&["sbom-files", "--job", "linux"])),
        [
            "iqleb-cli-linux-x64.cdx.json",
            "iqleb-desktop-linux-x64.cdx.json",
        ]
    );
    assert_eq!(
        lines(&xtask(&["sbom-files", "--job", "macos"])),
        [
            "iqleb-cli-macos-arm64.cdx.json",
            "iqleb-desktop-macos-arm64.cdx.json",
            "iqleb-cli-macos-x64.cdx.json",
            "iqleb-desktop-macos-x64.cdx.json",
        ]
    );
}

#[test]
fn the_table_names_each_package_and_locked_target() {
    let table = lines(&xtask(&["sbom-files", "--format", "table"]));
    assert!(table.contains(
        &"iqleb-desktop-linux-x64.cdx.json\tlinux\tiqleb\tx86_64-unknown-linux-gnu".to_string()
    ));
    assert!(table.contains(
        &"iqleb-shell-ext-windows-x64.cdx.json\twindows\tiqleb-shell-ext\tx86_64-pc-windows-msvc"
            .to_string()
    ));
    assert!(table.contains(
        &"iqleb-desktop-macos-arm64.cdx.json\tmacos\tiqleb\taarch64-apple-darwin".to_string()
    ));
    assert!(table.contains(
        &"iqleb-cli-macos-x64.cdx.json\tmacos\tiqleb-cli\tx86_64-apple-darwin".to_string()
    ));
    assert!(table
        .iter()
        .any(|row| row.starts_with("iqleb-frontend.cdx.json\twindows\tpnpm-lock.yaml")));
}

#[test]
fn an_unknown_job_or_format_is_refused() {
    assert!(!xtask(&["sbom-files", "--job", "freebsd"]).status.success());
    assert!(!xtask(&["sbom-files", "--format", "xml"]).status.success());
}

#[test]
fn the_listed_names_are_exactly_what_verify_checksums_accepts() {
    let dir = tempfile::tempdir().unwrap();
    let names = lines(&xtask(&["sbom-files"]));
    for name in &names {
        std::fs::write(dir.path().join(name), name).unwrap();
    }
    let dir_arg = dir.path().to_str().unwrap();
    let manifest = dir.path().join("SHA256SUMS");
    let manifest_arg = manifest.to_str().unwrap();
    assert!(
        xtask(&["sha256sums", "--dir", dir_arg, "--out", manifest_arg])
            .status
            .success()
    );
    let mut verify = vec!["verify-checksums", "--dir", dir_arg];
    for name in &names {
        verify.extend(["--expect", name]);
    }
    assert!(xtask(&verify).status.success());
    std::fs::remove_file(dir.path().join(&names[0])).unwrap();
    assert!(!xtask(&verify).status.success());
}
