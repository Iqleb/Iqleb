use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde_json::Value;

const ROOTS: [&str; 3] = ["iqleb", "iqleb-cli", "iqleb-shell-ext"];
pub(super) const TARGETS: [&str; 5] = [
    "x86_64-pc-windows-msvc",
    "aarch64-pc-windows-msvc",
    "x86_64-unknown-linux-gnu",
    "x86_64-apple-darwin",
    "aarch64-apple-darwin",
];
const CACHE_HINT: &str = "run `cargo fetch --locked` to fill the cargo cache";

pub(super) struct Package {
    pub(super) name: String,
    pub(super) version: String,
    pub(super) license: Option<String>,
    pub(super) repository: Option<String>,
    pub(super) license_file: Option<String>,
    pub(super) dir: PathBuf,
}

fn cargo(root: &Path, args: &[&str]) -> Result<String, String> {
    let output = Command::new("cargo")
        .current_dir(root)
        .args(args)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("failed to run cargo: {e}"))?;
    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    } else {
        Err(format!(
            "`cargo {}` failed ({CACHE_HINT}): {}",
            args.join(" "),
            String::from_utf8_lossy(&output.stderr).trim()
        ))
    }
}

fn text(value: &Value, key: &str) -> Option<String> {
    value.get(key)?.as_str().map(str::to_string)
}

pub(super) fn shipped(root: &Path) -> Result<Vec<Package>, String> {
    let metadata: Value = serde_json::from_str(&cargo(
        root,
        &["metadata", "--locked", "--offline", "--format-version", "1"],
    )?)
    .map_err(|e| format!("cargo metadata is not JSON: {e}"))?;
    let members: BTreeSet<&str> = metadata["workspace_members"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect();
    let packages = metadata["packages"].as_array().cloned().unwrap_or_default();
    let roots: Vec<&str> = ROOTS
        .into_iter()
        .filter(|name| {
            packages.iter().any(|p| {
                p["name"] == *name && p["id"].as_str().is_some_and(|id| members.contains(id))
            })
        })
        .collect();
    if roots.is_empty() {
        return Err(
            "none of the shipped roots iqleb, iqleb-cli, iqleb-shell-ext is a workspace member"
                .into(),
        );
    }
    let mut wanted = BTreeSet::new();
    for target in TARGETS {
        let mut args = vec![
            "tree",
            "--locked",
            "--offline",
            "-e",
            "normal",
            "--prefix",
            "none",
        ];
        args.extend(["--format", "{p}", "--target", target]);
        for name in &roots {
            args.extend(["-p", name]);
        }
        for line in cargo(root, &args)?.lines() {
            let mut words = line.split_whitespace();
            if let (Some(name), Some(version)) = (words.next(), words.next()) {
                wanted.insert((
                    name.to_string(),
                    version.trim_start_matches('v').to_string(),
                ));
            }
        }
    }
    let mut found = Vec::new();
    for (name, version) in wanted {
        let package = packages.iter().find(|p| {
            p["name"] == name.as_str()
                && p["version"] == version.as_str()
                && !p["id"].as_str().is_some_and(|id| members.contains(id))
        });
        let Some(package) = package else { continue };
        let manifest = text(package, "manifest_path").unwrap_or_default();
        let dir = Path::new(&manifest)
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_default();
        if !dir.is_dir() {
            return Err(format!(
                "{name} {version} is not in the cargo cache; {CACHE_HINT}"
            ));
        }
        found.push(Package {
            license: text(package, "license"),
            repository: text(package, "repository"),
            license_file: text(package, "license_file"),
            dir,
            name,
            version,
        });
    }
    Ok(found)
}
