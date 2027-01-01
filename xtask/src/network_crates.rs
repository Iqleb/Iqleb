use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::process::{Command, Stdio};

#[cfg(test)]
mod tests;

const USAGE: &str = "\
usage: cargo xtask network-crates

  Resolves the normal dependency tree of each shipped package (iqleb-cli,
  iqleb-core, iqleb-shell-ext and the desktop app iqleb) for the five desktop
  targets of deny.toml, all features on, and fails when a network crate
  appears where that package's allow list does not name it. The network
  crates are the deny.toml [bans] entries whose reason starts with
  `network:` plus the entries with `wrappers`. The CLI, core and
  shell-extension allow lists are empty; the desktop allow list is the
  deny.toml entries with `wrappers`, each with its reason. Local state only;
  needs the cargo cache (`cargo fetch --locked`).";

#[derive(Debug, PartialEq)]
struct NetworkCrate {
    name: String,
    desktop_reason: Option<String>,
}

fn quoted_value(entry: &str, key: &str) -> Option<String> {
    let start = entry.find(&format!("{key} = \""))? + key.len() + 4;
    let end = entry[start..].find('"')? + start;
    Some(entry[start..end].to_string())
}

fn section<'a>(deny_toml: &'a str, name: &str) -> impl Iterator<Item = &'a str> {
    let header = format!("[{name}]");
    deny_toml
        .lines()
        .map(str::trim)
        .skip_while(move |line| *line != header)
        .skip(1)
        .take_while(|line| !line.starts_with('['))
}

fn targets(deny_toml: &str) -> Vec<&str> {
    section(deny_toml, "graph")
        .skip_while(|line| !line.starts_with("targets = ["))
        .skip(1)
        .take_while(|line| *line != "]")
        .filter_map(|line| line.strip_prefix('"')?.strip_suffix("\","))
        .collect()
}

fn deny_entries(deny_toml: &str) -> Result<Vec<String>, String> {
    let mut entries = Vec::new();
    let mut open: Option<String> = None;
    for line in section(deny_toml, "bans") {
        if let Some(entry) = open.as_mut() {
            entry.push(' ');
            entry.push_str(line);
        } else if line.starts_with("{ crate") {
            open = Some(line.to_string());
        }
        if open
            .as_deref()
            .is_some_and(|entry| entry.ends_with("},") || entry.ends_with('}'))
        {
            entries.extend(open.take());
        }
    }
    match open {
        Some(entry) => Err(format!("deny.toml [bans] entry is not closed: {entry}")),
        None => Ok(entries),
    }
}

fn network_crates(deny_toml: &str) -> Result<Vec<NetworkCrate>, String> {
    Ok(deny_entries(deny_toml)?
        .iter()
        .filter_map(|entry| {
            let name = quoted_value(entry, "crate")?;
            let reason = quoted_value(entry, "reason").unwrap_or_default();
            if entry.contains("wrappers = [") {
                Some(NetworkCrate {
                    name,
                    desktop_reason: Some(reason),
                })
            } else if reason.starts_with("network:") {
                Some(NetworkCrate {
                    name,
                    desktop_reason: None,
                })
            } else {
                None
            }
        })
        .collect())
}

fn allowed<'a>(package: &str, crates: &'a [NetworkCrate]) -> BTreeMap<&'a str, &'a str> {
    if package != "iqleb" {
        return BTreeMap::new();
    }
    crates
        .iter()
        .filter_map(|c| Some((c.name.as_str(), c.desktop_reason.as_deref()?)))
        .collect()
}

fn names(tree: &str) -> BTreeSet<&str> {
    tree.lines()
        .filter_map(|line| line.split_whitespace().next())
        .collect()
}

fn violations<'a>(
    package: &str,
    linked: &BTreeSet<&'a str>,
    crates: &[NetworkCrate],
) -> Vec<&'a str> {
    let allow = allowed(package, crates);
    linked
        .iter()
        .copied()
        .filter(|name| crates.iter().any(|c| c.name == *name) && !allow.contains_key(name))
        .collect()
}

fn tree(repo_root: &Path, package: &str, targets: &[&str]) -> Result<String, String> {
    let mut args = vec![
        "tree",
        "--locked",
        "--offline",
        "--all-features",
        "-e",
        "normal",
        "--prefix",
        "none",
        "--format",
        "{p}",
        "-p",
        package,
    ];
    for target in targets {
        args.extend(["--target", target]);
    }
    let output = Command::new("cargo")
        .current_dir(repo_root)
        .args(&args)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("failed to run cargo: {e}"))?;
    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    } else {
        Err(format!(
            "`cargo {}` failed (run `cargo fetch --locked` to fill the cargo cache): {}",
            args.join(" "),
            String::from_utf8_lossy(&output.stderr).trim()
        ))
    }
}

pub(crate) fn run(args: &[String]) -> Result<(), String> {
    if args.iter().any(|a| a == "--help" || a == "-h") {
        println!("{USAGE}");
        return Ok(());
    }
    if let Some(arg) = args.first() {
        return Err(format!("unexpected argument {arg:?}\n\n{USAGE}"));
    }
    let repo_root = crate::repo_root()?;
    let deny_toml = std::fs::read_to_string(repo_root.join("deny.toml"))
        .map_err(|e| format!("reading deny.toml: {e}"))?;
    let crates = network_crates(&deny_toml)?;
    let targets = targets(&deny_toml);
    if crates.is_empty() || targets.is_empty() {
        return Err("deny.toml lists no network crate or no [graph] target".into());
    }
    let mut failures = Vec::new();
    for package in ["iqleb-cli", "iqleb-core", "iqleb-shell-ext", "iqleb"] {
        let tree = tree(&repo_root, package, &targets)?;
        let linked = names(&tree);
        let found = violations(package, &linked, &crates);
        if found.is_empty() {
            println!("network-crates: {package}: no network crate outside its allow list");
        }
        for (name, reason) in allowed(package, &crates) {
            if linked.contains(name) {
                println!("network-crates: {package}: allowed {name}: {reason}");
            }
        }
        for name in found {
            failures.push(format!(
                "{package} links network crate {name}, which its allow list does not name; \
                 see `cargo tree --all-features -e normal --target all -p {package} -i {name}`"
            ));
        }
    }
    if failures.is_empty() {
        Ok(())
    } else {
        Err(failures.join("\n"))
    }
}
