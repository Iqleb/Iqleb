use std::collections::BTreeSet;
use std::path::{Component, Path, PathBuf};

use crate::alloc_lint::lexer::{lex, Source};

pub(crate) const STEP: &str = "module-graph";

pub(crate) fn check(repo_root: &Path) -> Result<(), String> {
    let orphans = orphans(repo_root)?;
    if orphans.is_empty() {
        return Ok(());
    }
    let list: String = orphans
        .iter()
        .map(|path| format!("\n  {}", path.display()))
        .collect();
    Err(format!(
        "module-graph: no crate or test root reaches these files; declare each with `mod` or delete it:{list}"
    ))
}

fn orphans(repo_root: &Path) -> Result<Vec<PathBuf>, String> {
    let manifest = read(&repo_root.join("Cargo.toml"))?;
    let members = manifest
        .split_once("members = [")
        .and_then(|(_, rest)| rest.split_once(']'))
        .ok_or("module-graph: Cargo.toml has no `members = [...]` list")?
        .0;
    let mut reached = BTreeSet::new();
    let mut files = Vec::new();
    for member in members.split('"').skip(1).step_by(2) {
        let dir = repo_root.join(member);
        for root in roots(&dir)? {
            visit(&root, true, &mut reached)?;
        }
        for sources in ["src", "tests"] {
            rust_files(&dir.join(sources), &mut files)?;
        }
    }
    files.retain(|file| {
        [true, false].map(|mod_rs| reached.contains(&(file.clone(), mod_rs))) == [false; 2]
    });
    let mut orphans: Vec<PathBuf> = files
        .iter()
        .map(|file| file.strip_prefix(repo_root).unwrap_or(file).to_path_buf())
        .collect();
    orphans.sort();
    Ok(orphans)
}

fn roots(dir: &Path) -> Result<Vec<PathBuf>, String> {
    let manifest = read(&dir.join("Cargo.toml"))?;
    let mut roots: Vec<PathBuf> = ["src/lib.rs", "src/main.rs", "build.rs"]
        .iter()
        .map(|name| dir.join(name))
        .collect();
    roots.extend(manifest.lines().filter_map(|line| {
        let value = line.trim().strip_prefix("path = \"")?.strip_suffix('"')?;
        value.ends_with(".rs").then(|| dir.join(value))
    }));
    for (auto, folder) in [("autobins", "src/bin"), ("autotests", "tests")] {
        let off = format!("{auto} = false");
        if manifest.lines().any(|line| line.trim() == off) {
            continue;
        }
        for entry in entries(&dir.join(folder))? {
            if entry.is_dir() {
                roots.push(entry.join("main.rs"));
            } else {
                roots.push(entry);
            }
        }
    }
    roots.retain(|root| root.extension().is_some_and(|e| e == "rs") && root.is_file());
    Ok(roots)
}

fn visit(file: &Path, mod_rs: bool, reached: &mut BTreeSet<(PathBuf, bool)>) -> Result<(), String> {
    if !reached.insert((file.to_path_buf(), mod_rs)) {
        return Ok(());
    }
    let file_dir = file.parent().unwrap_or(Path::new(""));
    let own_dir = match file.file_stem() {
        Some(stem) if !mod_rs => file_dir.join(stem),
        _ => file_dir.to_path_buf(),
    };
    for found in declarations(&lex(&read(file)?), file_dir, &own_dir) {
        let (target, target_mod_rs) = match found {
            Found::Path(target) => (target, true),
            Found::Module(dir, name) => {
                let flat = dir.join(format!("{name}.rs"));
                if flat.is_file() {
                    (flat, false)
                } else {
                    (dir.join(name).join("mod.rs"), true)
                }
            }
        };
        if target.is_file() {
            visit(&target, target_mod_rs, reached)?;
        }
    }
    Ok(())
}

enum Found {
    Path(PathBuf),
    Module(PathBuf, String),
}

fn declarations(source: &Source, file_dir: &Path, own_dir: &Path) -> Vec<Found> {
    let tokens = tokens(&source.mask);
    let is = |index: usize, text: &str| tokens.get(index).is_some_and(|t| t.1 == text);
    let mut found = Vec::new();
    let mut inline: Vec<(usize, PathBuf)> = Vec::new();
    let mut depth = 0;
    let mut path: Option<String> = None;
    let mut brackets = 0;
    for (index, (at, token)) in tokens.iter().enumerate() {
        match token.as_str() {
            "[" => brackets += 1,
            "]" => brackets -= 1,
            "path" if brackets > 0 && is(index + 1, "=") => path = literal(&source.code, *at),
            "include" if is(index + 1, "!") => {
                if is(index + 2, "(") && is(index + 3, "\"") {
                    if let Some(name) = literal(&source.code, *at) {
                        found.push(Found::Path(normalize(&file_dir.join(name))));
                    }
                }
            }
            "mod" => {
                let Some((_, name)) = tokens.get(index + 1) else {
                    continue;
                };
                let name = name.strip_prefix("r#").unwrap_or(name);
                let parent = inline.last().map_or(own_dir, |(_, dir)| dir.as_path());
                let base = if inline.is_empty() { file_dir } else { parent };
                if is(index + 2, ";") {
                    found.push(match path.take() {
                        Some(path) => Found::Path(normalize(&base.join(path))),
                        None => Found::Module(parent.to_path_buf(), name.to_string()),
                    });
                } else if is(index + 2, "{") {
                    let dir = match path.take() {
                        Some(path) => base.join(path),
                        None => parent.join(name),
                    };
                    inline.push((depth, dir));
                }
            }
            "{" => {
                depth += 1;
                path = None;
            }
            "}" => {
                depth -= 1;
                path = None;
                if inline.last().is_some_and(|(open, _)| *open == depth) {
                    inline.pop();
                }
            }
            ";" => path = None,
            _ => {}
        }
    }
    found
}

fn tokens(mask: &[char]) -> Vec<(usize, String)> {
    let word = |c: char| c.is_alphanumeric() || c == '_' || c == '#';
    let mut tokens: Vec<(usize, String)> = Vec::new();
    let mut joined = false;
    for (at, &c) in mask.iter().enumerate() {
        match tokens.last_mut() {
            Some((_, last)) if joined && word(c) && (c != '#' || last == "r") => last.push(c),
            _ if c.is_whitespace() => {}
            _ => tokens.push((at, c.to_string())),
        }
        joined = word(c) && c != '#' || joined && c == '#';
    }
    tokens
}

fn literal(code: &[char], from: usize) -> Option<String> {
    let mut rest = code[from..].iter().skip_while(|&&c| c != '"');
    rest.next()?;
    Some(rest.take_while(|&&c| c != '"').collect())
}

fn normalize(path: &Path) -> PathBuf {
    path.components().fold(PathBuf::new(), |mut out, part| {
        match part {
            Component::ParentDir => {
                out.pop();
            }
            Component::CurDir => {}
            part => out.push(part),
        }
        out
    })
}

fn rust_files(dir: &Path, files: &mut Vec<PathBuf>) -> Result<(), String> {
    for entry in entries(dir)? {
        if entry.is_dir() {
            rust_files(&entry, files)?;
        } else if entry.extension().is_some_and(|e| e == "rs") {
            files.push(entry);
        }
    }
    Ok(())
}

fn entries(dir: &Path) -> Result<Vec<PathBuf>, String> {
    if !dir.is_dir() {
        return Ok(Vec::new());
    }
    std::fs::read_dir(dir)
        .and_then(|list| list.map(|entry| entry.map(|e| e.path())).collect())
        .map_err(|e| format!("{}: {e}", dir.display()))
}

fn read(path: &Path) -> Result<String, String> {
    std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))
}

#[cfg(test)]
mod tests;
