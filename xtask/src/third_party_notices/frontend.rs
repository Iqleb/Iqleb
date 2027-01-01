use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use super::graph::Package;

const LOCKFILE: &str = "pnpm-lock.yaml";
const INSTALL_HINT: &str = "run `pnpm install --frozen-lockfile --offline`";

fn key(raw: &str) -> String {
    raw.trim().trim_matches('\'').to_string()
}

fn version(raw: &str) -> String {
    let raw = raw.trim().trim_matches('\'');
    raw.split('(').next().unwrap_or(raw).to_string()
}

fn production_roots(lines: &[&str]) -> Vec<(String, String)> {
    let mut roots = Vec::new();
    let mut in_root = false;
    let mut in_dependencies = false;
    let mut name = String::new();
    for line in lines {
        let indent = line.len() - line.trim_start().len();
        match (indent, line.trim()) {
            (0, "importers:") => {}
            (0, text) if !text.is_empty() => in_root = false,
            (2, ".:") => in_root = true,
            (2, text) if !text.is_empty() => in_root = false,
            (4, text) if in_root => in_dependencies = text == "dependencies:",
            (6, text) if in_root && in_dependencies => {
                name = key(text.trim_end_matches(':'));
            }
            (8, text) if in_root && in_dependencies => {
                if let Some(value) = text.strip_prefix("version:") {
                    roots.push((name.clone(), version(value)));
                }
            }
            _ => {}
        }
    }
    roots
}

fn snapshot_dependencies(lines: &[&str], package: &str, version_: &str) -> Vec<(String, String)> {
    let mut found = Vec::new();
    let mut in_snapshots = false;
    let mut in_package = false;
    let mut in_dependencies = false;
    for line in lines {
        let indent = line.len() - line.trim_start().len();
        let text = line.trim();
        if indent == 0 && !text.is_empty() {
            in_snapshots = text == "snapshots:";
            continue;
        }
        if !in_snapshots {
            continue;
        }
        match indent {
            2 => {
                let header = key(text.trim_end_matches(": {}").trim_end_matches(':'));
                in_package = version(&header) == format!("{package}@{version_}");
                in_dependencies = false;
            }
            4 if in_package => in_dependencies = text == "dependencies:",
            6 if in_package && in_dependencies => {
                if let Some((name, value)) = text.rsplit_once(": ") {
                    found.push((key(name), version(value)));
                }
            }
            _ => {}
        }
    }
    found
}

fn production_closure(lockfile: &str) -> Vec<(String, String)> {
    let lines: Vec<&str> = lockfile.lines().collect();
    let mut pending = production_roots(&lines);
    let mut seen = BTreeSet::new();
    while let Some((name, version)) = pending.pop() {
        if seen.insert((name.clone(), version.clone())) {
            pending.extend(snapshot_dependencies(&lines, &name, &version));
        }
    }
    seen.into_iter().collect()
}

pub(crate) fn package_dir(root: &Path, name: &str, version: &str) -> Result<PathBuf, String> {
    let store = root.join("node_modules/.pnpm");
    let prefix = format!("{}@{version}", name.replace('/', "+"));
    let entries = std::fs::read_dir(&store)
        .map_err(|e| format!("{}: {e}; {INSTALL_HINT}", store.display()))?;
    for entry in entries.filter_map(Result::ok) {
        let entry_name = entry.file_name().to_string_lossy().into_owned();
        if entry_name == prefix || entry_name.starts_with(&format!("{prefix}_")) {
            return Ok(entry.path().join("node_modules").join(name));
        }
    }
    Err(format!(
        "{name} {version} is not in {}; {INSTALL_HINT}",
        store.display()
    ))
}

pub(crate) fn closure(root: &Path) -> Result<Vec<(String, String)>, String> {
    let path = root.join(LOCKFILE);
    let lockfile =
        std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(production_closure(&lockfile))
}

pub(super) fn shipped(root: &Path) -> Result<Vec<Package>, String> {
    let mut packages = Vec::new();
    for (name, version) in closure(root)? {
        let dir = package_dir(root, &name, &version)?;
        let manifest_path = dir.join("package.json");
        let manifest: serde_json::Value = serde_json::from_slice(
            &std::fs::read(&manifest_path)
                .map_err(|e| format!("{}: {e}", manifest_path.display()))?,
        )
        .map_err(|e| format!("{}: {e}", manifest_path.display()))?;
        let text = |field: &str| {
            manifest
                .get(field)
                .and_then(|v| v.as_str())
                .map(String::from)
        };
        packages.push(Package {
            name,
            version,
            license: text("license"),
            repository: manifest
                .get("repository")
                .and_then(|r| r.as_str().or_else(|| r.get("url").and_then(|u| u.as_str())))
                .map(String::from),
            license_file: None,
            dir,
        });
    }
    Ok(packages)
}
