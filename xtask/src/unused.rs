use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde_json::Value;

use crate::alloc_lint::lexer::lex;

#[cfg(test)]
mod tests;

const KEPT_DEPENDENCIES: &[(&str, &str)] = &[
    ("iqleb", "cookie"),
    ("iqleb", "field-offset"),
    ("iqleb", "pin-project-lite"),
    ("iqleb", "tao"),
    ("iqleb", "url"),
    ("iqleb-shell-ext", "windows-core"),
];

const INTERNAL_PACKAGES: &[&str] = &["iqleb", "iqleb-bench", "iqleb-cli", "xtask"];

const ITEM_KEYWORDS: &[&str] = &[
    "const", "async", "unsafe", "extern", "\"", "fn", "struct", "enum", "trait", "type", "static",
    "mod", "union", "mut",
];

const BEFORE_GLOBAL_PATH: &[&str] = &[
    "as", "break", "dyn", "else", "for", "impl", "in", "match", "mut", "return", "use", "where",
];

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Kind {
    Normal,
    Dev,
    Build,
}

struct Package {
    name: String,
    dir: PathBuf,
    dependencies: BTreeSet<(String, String, Kind)>,
}

struct Source {
    dir: PathBuf,
    path: PathBuf,
    tokens: Vec<String>,
}

impl Source {
    fn new(dir: &Path, path: &str, text: &str) -> Self {
        Source {
            dir: dir.to_path_buf(),
            path: PathBuf::from(path),
            tokens: tokens(text),
        }
    }

    fn serves(&self, kind: Kind) -> bool {
        let build = self.path == Path::new("build.rs");
        match kind {
            Kind::Normal => self.path.starts_with("src"),
            Kind::Dev => !build,
            Kind::Build => build,
        }
    }
}

fn is_word(token: &str) -> bool {
    token.starts_with(|c: char| c.is_alphanumeric() || c == '_')
}

fn tokens(text: &str) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    let mut in_word = false;
    for c in lex(text).mask {
        let word = c.is_alphanumeric() || c == '_';
        if word && in_word {
            found.last_mut().expect("a word is open").push(c);
        } else if !c.is_whitespace() {
            found.push(c.to_string());
        }
        in_word = word;
    }
    found
}

fn names_crate(tokens: &[String], ident: &str) -> bool {
    let at = |i: usize| tokens.get(i).map_or("", String::as_str);
    tokens.iter().enumerate().any(|(i, token)| {
        if token != ident {
            return false;
        }
        if i > 0 && (at(i - 1) == "use" || (i > 1 && at(i - 2) == "extern")) {
            return true;
        }
        let nested = i > 2
            && at(i - 1) == ":"
            && at(i - 2) == ":"
            && is_word(at(i - 3))
            && !BEFORE_GLOBAL_PATH.contains(&at(i - 3));
        at(i + 1) == ":" && at(i + 2) == ":" && !nested
    })
}

fn unused_dependencies(
    packages: &[Package],
    sources: &[Source],
    kept: &[(&str, &str)],
) -> Vec<String> {
    let mut stale: BTreeSet<(&str, &str)> = kept.iter().copied().collect();
    let mut found = Vec::new();
    for package in packages {
        for (name, ident, kind) in &package.dependencies {
            let used = sources.iter().any(|source| {
                source.dir == package.dir
                    && source.serves(*kind)
                    && names_crate(&source.tokens, ident)
            });
            let entry = (package.name.as_str(), name.as_str());
            if !used && kept.contains(&entry) {
                stale.remove(&entry);
            } else if !used {
                found.push(format!(
                    "{}: dependency {name} is not named where its kind is used; remove it, \
                     move it to the right section, or add it to KEPT_DEPENDENCIES in xtask/src/unused.rs",
                    package.name
                ));
            }
        }
    }
    found.extend(stale.iter().map(|(package, name)| {
        format!("{package}: KEPT_DEPENDENCIES lists {name}, which is used or no longer declared")
    }));
    found
}

fn declared_pub(tokens: &[String]) -> impl Iterator<Item = &str> {
    tokens.iter().enumerate().filter_map(|(i, token)| {
        if token != "pub" {
            return None;
        }
        let keywords = tokens[i + 1..]
            .iter()
            .take_while(|token| ITEM_KEYWORDS.contains(&token.as_str()))
            .count();
        let name = tokens.get(i + 1 + keywords)?;
        (keywords > 0 && is_word(name)).then_some(name.as_str())
    })
}

fn occurrences(sources: &[Source]) -> BTreeMap<&str, usize> {
    let mut counts = BTreeMap::new();
    for source in sources {
        let mut reexport = false;
        for (i, token) in source.tokens.iter().enumerate() {
            reexport |= token == "use" && i > 0 && source.tokens[i - 1] == "pub";
            if !reexport {
                *counts.entry(token.as_str()).or_default() += 1;
            }
            reexport &= token != ";";
        }
    }
    counts
}

fn unused_pub(packages: &[Package], sources: &[Source], internal: &[&str]) -> Vec<String> {
    let mut declared: BTreeMap<&str, Vec<String>> = BTreeMap::new();
    for source in sources.iter().filter(|source| source.serves(Kind::Normal)) {
        let Some(package) = packages.iter().find(|package| package.dir == source.dir) else {
            continue;
        };
        if internal.contains(&package.name.as_str()) {
            for name in declared_pub(&source.tokens) {
                let site = format!("{}: {}", package.name, source.path.display());
                declared.entry(name).or_default().push(site);
            }
        }
    }
    let counts = occurrences(sources);
    declared
        .into_iter()
        .filter(|(name, sites)| counts[name] == sites.len())
        .flat_map(|(name, sites)| {
            sites
                .into_iter()
                .map(move |site| format!("{site}: pub item {name} is named nowhere else; remove it or make it pub(crate)"))
        })
        .collect()
}

fn output(repo_root: &Path, program: &str, args: &[&str]) -> Result<Vec<u8>, String> {
    let output = Command::new(program)
        .current_dir(repo_root)
        .args(args)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("failed to run {program}: {e}"))?;
    if output.status.success() {
        Ok(output.stdout)
    } else {
        Err(format!(
            "`{program} {}` failed: {}",
            args.join(" "),
            String::from_utf8_lossy(&output.stderr).trim()
        ))
    }
}

fn packages(metadata: &Value) -> Option<Vec<Package>> {
    let dependency = |entry: &Value| {
        let name = entry["name"].as_str()?;
        let ident = entry["rename"].as_str().unwrap_or(name).replace('-', "_");
        let kind = match entry["kind"].as_str() {
            Some("dev") => Kind::Dev,
            Some("build") => Kind::Build,
            _ => Kind::Normal,
        };
        Some((name.to_string(), ident, kind))
    };
    let package = |entry: &Value| {
        let manifest = Path::new(entry["manifest_path"].as_str()?);
        Some(Package {
            name: entry["name"].as_str()?.to_string(),
            dir: manifest.parent()?.to_path_buf(),
            dependencies: entry["dependencies"]
                .as_array()?
                .iter()
                .map(dependency)
                .collect::<Option<_>>()?,
        })
    };
    metadata["packages"]
        .as_array()?
        .iter()
        .map(package)
        .collect()
}

fn workspace() -> Result<(Vec<Package>, Vec<Source>), String> {
    let repo_root = crate::repo_root()?;
    let metadata = output(
        &repo_root,
        "cargo",
        &[
            "metadata",
            "--locked",
            "--offline",
            "--no-deps",
            "--format-version",
            "1",
        ],
    )?;
    let metadata: Value =
        serde_json::from_slice(&metadata).map_err(|e| format!("reading cargo metadata: {e}"))?;
    let packages = packages(&metadata).ok_or("cargo metadata has an unexpected shape")?;
    let root = metadata["workspace_root"]
        .as_str()
        .ok_or("cargo metadata names no workspace root")?;
    let listing = output(
        &repo_root,
        "git",
        &[
            "ls-files",
            "-z",
            "--cached",
            "--others",
            "--exclude-standard",
            "--",
            "*.rs",
        ],
    )?;
    let mut sources = Vec::new();
    for file in String::from_utf8_lossy(&listing).split_terminator('\0') {
        let path = Path::new(root).join(file);
        if !path.is_file() {
            continue;
        }
        let bytes = std::fs::read(&path).map_err(|e| format!("reading {file}: {e}"))?;
        let dir = path
            .ancestors()
            .skip(1)
            .find(|dir| dir.join("Cargo.toml").is_file())
            .ok_or_else(|| format!("{file} belongs to no Cargo package"))?;
        let inside = path.strip_prefix(dir).map_err(|e| format!("{file}: {e}"))?;
        sources.push(Source::new(
            dir,
            &inside.to_string_lossy(),
            &String::from_utf8_lossy(&bytes),
        ));
    }
    Ok((packages, sources))
}

fn report(
    command: &str,
    args: &[String],
    check: impl Fn(&[Package], &[Source]) -> Vec<String>,
) -> Result<(), String> {
    if let Some(arg) = args.first() {
        return Err(format!("unexpected argument {arg:?}; {command} takes none"));
    }
    let (packages, sources) = workspace()?;
    let found = check(&packages, &sources);
    if found.is_empty() {
        println!("{command}: nothing unused in {} files", sources.len());
        Ok(())
    } else {
        Err(found.join("\n"))
    }
}

pub(crate) fn run_deps(args: &[String]) -> Result<(), String> {
    report("unused-deps", args, |packages, sources| {
        unused_dependencies(packages, sources, KEPT_DEPENDENCIES)
    })
}

pub(crate) fn run_pub(args: &[String]) -> Result<(), String> {
    report("unused-pub", args, |packages, sources| {
        unused_pub(packages, sources, INTERNAL_PACKAGES)
    })
}
