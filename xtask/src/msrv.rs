//! Checks workspace and CI minimum Rust version alignment.

use std::path::{Path, PathBuf};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("xtask/ has a parent")
        .to_path_buf()
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|e| panic!("reading {}: {e}", path.display()))
}

fn declared_floor(root_manifest: &str) -> String {
    let mut in_workspace_package = false;
    for line in root_manifest.lines() {
        if line.starts_with('[') {
            in_workspace_package = line.trim() == "[workspace.package]";
            continue;
        }
        if in_workspace_package {
            if let Some(value) = line.strip_prefix("rust-version") {
                return value
                    .trim_start_matches([' ', '='])
                    .trim()
                    .trim_matches('"')
                    .to_string();
            }
        }
    }
    panic!("the root Cargo.toml declares no rust-version in [workspace.package]");
}

fn members(root_manifest: &str) -> Vec<String> {
    let start = root_manifest
        .find("members = [")
        .expect("the root Cargo.toml declares no workspace members");
    let rest = &root_manifest[start..];
    let end = rest.find(']').expect("unterminated members array");
    let mut out = Vec::new();
    let mut chars = rest[..end].chars();
    while let Some(c) = chars.next() {
        if c == '"' {
            out.push(chars.by_ref().take_while(|&c| c != '"').collect());
        }
    }
    assert!(!out.is_empty(), "the workspace members array parsed empty");
    out
}

fn msrv_job_toolchain(ci_yml: &str) -> String {
    let mut in_msrv_job = false;
    for line in ci_yml.lines() {
        if let Some(name) = line.strip_prefix("  ") {
            if !name.starts_with(' ') && name.ends_with(':') && !name.starts_with('#') {
                in_msrv_job = name == "msrv:";
            }
        }
        if in_msrv_job {
            if let Some(value) = line.trim_start().strip_prefix("toolchain:") {
                return value.trim().trim_matches(['"', '\'']).to_string();
            }
        }
    }
    panic!("ci.yml has no `msrv` job with a `toolchain:` — did the job get renamed?");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn msrv_policy_holds() {
        let root = repo_root();
        let root_manifest = read(&root.join("Cargo.toml"));
        let floor = declared_floor(&root_manifest);

        assert_eq!(
            floor.split('.').count(),
            3,
            "rust-version is `{floor}`; spell the MSRV in full (e.g. 1.89.0) so \
             ci.yml's msrv job can compare it against `rustc --version`"
        );
        assert!(
            floor
                .split('.')
                .all(|part| !part.is_empty() && part.chars().all(|c| c.is_ascii_digit())),
            "rust-version `{floor}` is not a plain three-component version"
        );

        for member in members(&root_manifest) {
            let manifest_path = root.join(&member).join("Cargo.toml");
            let manifest = read(&manifest_path);
            assert!(
                manifest.contains("rust-version.workspace = true"),
                "{member}/Cargo.toml does not inherit the MSRV — add \
                 `rust-version.workspace = true` beside `edition.workspace = true`. \
                 Every member declares the floor or the floor means nothing \
                 (see CONTRIBUTING.md, and xtask/src/msrv.rs for why)."
            );
        }

        let ci_yml = read(&root.join(".github/workflows/ci.yml"));
        let toolchain = msrv_job_toolchain(&ci_yml);
        assert_eq!(
            toolchain, floor,
            "ci.yml's msrv job installs {toolchain} but Cargo.toml declares \
             {floor} — the job would be checking a compiler nobody claimed. \
             Move both in the same commit."
        );
    }

    #[test]
    fn the_parsers_read_this_repository_s_actual_shapes() {
        let root_manifest = read(&repo_root().join("Cargo.toml"));
        assert_eq!(declared_floor(&root_manifest), "1.90.0");
        assert!(
            members(&root_manifest).contains(&"core".to_string()),
            "members parsed as {:?}",
            members(&root_manifest)
        );

        assert_eq!(
            declared_floor("[workspace.package]\nrust-version = \"1.70.0\"\n"),
            "1.70.0"
        );
        assert_eq!(
            declared_floor(
                "[package]\nrust-version = \"9.9.9\"\n\
                 [workspace.package]\nrust-version = \"1.70.0\"\n"
            ),
            "1.70.0"
        );
        assert_eq!(members("members = [\"a\", \"b/c\"]\n"), ["a", "b/c"]);
        assert_eq!(
            msrv_job_toolchain(
                "jobs:\n  rust:\n    with:\n      toolchain: stable\n  \
                 msrv:\n    with:\n      toolchain: \"1.70.0\"\n"
            ),
            "1.70.0",
            "the toolchain must come from the msrv job, not the first job in the file"
        );
    }
}
