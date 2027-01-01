use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

const USAGE: &str = "\
usage: cargo xtask gen-test-registry [--check]

  --check  Fail, without writing, when a registry differs from what the
           directory listing produces. Both preflight profiles run this.

Rewrites core/tests/integration*.rs and the tests/integration.rs of cli,
iqleb-image and xtask from the test files beside them. A new top-level test file or
`<dir>/mod.rs` joins `integration`; a module already held by a lighter
registry stays there; a module whose file is gone, or that two registries
hold, is dropped from all but one. A file named by a `[[test]]`
stanza of the crate's Cargo.toml is a binary of its own and joins no
registry. Each registry is sorted by module name.";

const COMMON: &str = "common/mod.rs";

struct Group {
    dir: &'static str,
    registries: &'static [&'static str],
}

const GROUPS: [Group; 4] = [
    Group {
        dir: "core/tests",
        registries: &[
            "integration.rs",
            "integration_archives.rs",
            "integration_columnar.rs",
            "integration_documents.rs",
            "integration_markup.rs",
            "integration_media.rs",
            "integration_spreadsheets.rs",
            "integration_text.rs",
        ],
    },
    Group {
        dir: "cli/tests",
        registries: &["integration.rs"],
    },
    Group {
        dir: "iqleb-image/tests",
        registries: &["integration.rs"],
    },
    Group {
        dir: "xtask/tests",
        registries: &["integration.rs"],
    },
];

#[derive(Clone)]
struct Entry {
    attrs: Vec<String>,
    path: String,
    name: String,
}

fn parse(text: &str) -> Result<Vec<Entry>, String> {
    let mut entries = Vec::new();
    let mut attrs = Vec::new();
    let mut path = None;
    for line in text.lines().filter(|line| !line.is_empty()) {
        if let Some(value) = line
            .strip_prefix("#[path = \"")
            .and_then(|rest| rest.strip_suffix("\"]"))
        {
            path = Some(value.to_string());
        } else if line.starts_with("#[") {
            attrs.push(line.to_string());
        } else if let Some(name) = line
            .strip_prefix("mod ")
            .and_then(|rest| rest.strip_suffix(';'))
        {
            let path = path
                .take()
                .ok_or_else(|| format!("`{line}` has no #[path] attribute"))?;
            entries.push(Entry {
                attrs: std::mem::take(&mut attrs),
                path,
                name: name.to_string(),
            });
        } else {
            return Err(format!("unrecognised registry line `{line}`"));
        }
    }
    Ok(entries)
}

fn render(entries: &[Entry]) -> String {
    entries
        .iter()
        .flat_map(|entry| {
            entry.attrs.iter().cloned().chain([
                format!("#[path = \"{}\"]", entry.path),
                format!("mod {};", entry.name),
            ])
        })
        .map(|line| line + "\n")
        .collect()
}

fn module_name(path: &str) -> String {
    path.strip_suffix("/mod.rs")
        .or_else(|| path.strip_suffix(".rs"))
        .unwrap_or(path)
        .to_string()
}

fn regenerate(registries: &[String], discovered: &BTreeSet<String>) -> Result<Vec<String>, String> {
    let parsed = registries
        .iter()
        .map(|text| parse(text))
        .collect::<Result<Vec<_>, _>>()?;
    let mut owner: BTreeMap<&str, usize> = BTreeMap::new();
    for (index, entries) in parsed.iter().enumerate() {
        for entry in entries.iter().filter(|entry| entry.path != COMMON) {
            let held = owner.entry(&entry.path).or_insert(index);
            if *held == 0 {
                *held = index;
            }
        }
    }
    let mut result: Vec<Vec<Entry>> = parsed
        .iter()
        .enumerate()
        .map(|(index, entries)| {
            let mut kept: Vec<Entry> = Vec::new();
            for entry in entries {
                let mine = entry.path == COMMON || owner[entry.path.as_str()] == index;
                if mine
                    && discovered.contains(&entry.path)
                    && !kept.iter().any(|seen| seen.path == entry.path)
                {
                    kept.push(entry.clone());
                }
            }
            kept
        })
        .collect();
    for path in discovered {
        if path != COMMON && !owner.contains_key(path.as_str()) {
            result[0].push(Entry {
                attrs: Vec::new(),
                path: path.clone(),
                name: module_name(path),
            });
        }
    }
    Ok(result
        .iter_mut()
        .map(|entries| {
            entries.sort_by(|a, b| a.name.cmp(&b.name));
            render(entries)
        })
        .collect())
}

fn discover(dir: &Path, manifest: &str) -> Result<BTreeSet<String>, String> {
    let mut found = BTreeSet::new();
    for entry in std::fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))? {
        let entry = entry.map_err(|e| e.to_string())?;
        let name = entry.file_name().to_string_lossy().into_owned();
        let path = if entry.path().is_dir() {
            format!("{name}/mod.rs")
        } else if name.ends_with(".rs") {
            name
        } else {
            continue;
        };
        let standalone = manifest.contains(&format!("path = \"tests/{path}\""));
        if !standalone && dir.join(&path).is_file() {
            found.insert(path);
        }
    }
    Ok(found)
}

pub(crate) fn check() -> Result<(), String> {
    sync(false)
}

fn sync(write: bool) -> Result<(), String> {
    sync_in(&crate::repo_root()?, write)
}

fn sync_in(root: &Path, write: bool) -> Result<(), String> {
    let mut stale = Vec::new();
    for group in &GROUPS {
        let dir = root.join(group.dir);
        let manifest = std::fs::read_to_string(dir.join("../Cargo.toml"))
            .map_err(|e| format!("{}: {e}", group.dir))?;
        let current = group
            .registries
            .iter()
            .map(|name| std::fs::read_to_string(dir.join(name)).map_err(|e| format!("{name}: {e}")))
            .collect::<Result<Vec<_>, _>>()?;
        let wanted = regenerate(&current, &discover(&dir, &manifest)?)?;
        for ((name, old), new) in group.registries.iter().zip(&current).zip(&wanted) {
            if old != new {
                stale.push(format!("{}/{name}", group.dir));
                if write {
                    std::fs::write(dir.join(name), new).map_err(|e| format!("{name}: {e}"))?;
                }
            }
        }
    }
    match (write, stale.is_empty()) {
        (false, false) => Err(format!(
            "stale test registries {stale:?}; run `cargo xtask gen-test-registry` and commit the result"
        )),
        (true, _) => {
            println!("test registries rewritten: {} file(s) changed", stale.len());
            Ok(())
        }
        _ => Ok(()),
    }
}

pub(crate) fn run(args: &[String]) -> Result<(), String> {
    match args {
        [] => sync(true),
        [flag] if flag == "--check" => sync(false),
        [flag] if flag == "--help" || flag == "-h" => {
            println!("{USAGE}");
            Ok(())
        }
        _ => Err(format!("unexpected arguments {args:?}\n{USAGE}")),
    }
}

#[cfg(test)]
mod tests;
