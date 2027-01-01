use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Instant;

mod allowlist;
mod bound;
mod exempt;
pub(crate) mod lexer;
mod moves;
pub(crate) mod sites;

#[cfg(test)]
mod tests;

pub(crate) const ROOTS: &[&str] = &["core/src", "iqleb-image/src"];
pub(crate) const HELPER_MODULE: &str = "core/src/read/guard/budget.rs";
pub(crate) const IMAGE_HELPER_MODULE: &str = "iqleb-image/src/charge.rs";
pub(crate) const HELPERS: &[&str] = &[
    "charged_vec",
    "charged_read_exact",
    "charged_read_to_end",
    "charged_repeat",
];
pub(crate) const ALLOWLIST: &str = ".agents/policy/alloc-lint-allowlist.txt";
const BASE_REF: &str = "origin/main";
const SEED_REASON: &str = "not yet migrated to the charge helpers";

const USAGE: &str = "\
usage: cargo xtask alloc-lint [--print | --summary | --rewrite-moves [--fail-if-rewritten]]

Scans non-test Rust under core/src and iqleb-image/src for allocations sized
by something that is not a literal, a const or a charged helper call, and
fails on any site not listed in .agents/policy/alloc-lint-allowlist.txt or
any entry that no longer matches a site. --print writes the current sites as
allowlist entries on stdout and checks nothing; --summary prints the count
per crate and family and checks nothing. --rewrite-moves rewrites the path of
an entry whose snippet equals the snippet of exactly one unmatched site at a
different path, when no other unmatched entry has that snippet, prints each
rewrite and checks nothing else; --fail-if-rewritten then fails if it
rewrote anything.";

pub(crate) struct Found {
    pub(crate) path: String,
    pub(crate) line: usize,
    pub(crate) family: sites::Family,
    pub(crate) snippet: String,
}

fn rust_files(dir: &Path, relative: &str, out: &mut Vec<String>) -> Result<(), String> {
    let mut entries: Vec<_> = std::fs::read_dir(dir)
        .map_err(|e| format!("reading {}: {e}", dir.display()))?
        .collect::<Result<_, _>>()
        .map_err(|e| format!("reading {}: {e}", dir.display()))?;
    entries.sort_by_key(|entry| entry.file_name());
    for entry in entries {
        let name = entry.file_name().to_string_lossy().to_string();
        let child = format!("{relative}/{name}");
        let kind = entry
            .file_type()
            .map_err(|e| format!("reading {child}: {e}"))?;
        if kind.is_dir() {
            rust_files(&entry.path(), &child, out)?;
        } else if kind.is_file() && name.ends_with(".rs") {
            out.push(child);
        }
    }
    Ok(())
}

fn collapse(chars: &[char]) -> String {
    chars
        .iter()
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

pub(crate) fn scan(repo_root: &Path) -> Result<Vec<Found>, String> {
    let mut files = Vec::new();
    for root in ROOTS {
        rust_files(&repo_root.join(root), root, &mut files)?;
    }
    let mut parsed = Vec::new();
    let mut exempt = exempt::ExemptFiles::new();
    for file in &files {
        let bytes =
            std::fs::read(repo_root.join(file)).map_err(|e| format!("reading {file}: {e}"))?;
        let source = lexer::lex(&String::from_utf8_lossy(&bytes));
        let info = exempt::test_info(&source);
        exempt.add_modules(Path::new(file), &info.modules);
        parsed.push((file, source, info));
    }
    let mut found = Vec::new();
    for (file, source, info) in &parsed {
        if file.as_str() == HELPER_MODULE
            || file.as_str() == IMAGE_HELPER_MODULE
            || info.whole_file
            || exempt.contains(&PathBuf::from(file))
        {
            continue;
        }
        for site in sites::find_sites(source) {
            let in_test = info
                .ranges
                .iter()
                .any(|&(from, to)| site.start >= from && site.start <= to);
            if site.bounded || in_test {
                continue;
            }
            let line_start = source.code[..site.start]
                .iter()
                .rposition(|&c| c == '\n')
                .map_or(0, |p| p + 1);
            found.push(Found {
                path: (*file).clone(),
                line: source.code[..site.start]
                    .iter()
                    .filter(|&&c| c == '\n')
                    .count()
                    + 1,
                family: site.family,
                snippet: collapse(&source.code[line_start..=site.end]),
            });
        }
    }
    Ok(found)
}

fn base_allowlist_with(repo_root: &Path, git: &str) -> Result<Option<String>, String> {
    let run = |args: &[&str]| -> Result<Option<String>, String> {
        let output = Command::new(git)
            .current_dir(repo_root)
            .args(args)
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
            .map_err(|e| format!("could not start {git}: {e}"))?;
        Ok(output.status.success().then(|| {
            String::from_utf8_lossy(&output.stdout)
                .trim_end()
                .to_string()
        }))
    };
    let Some(base) = run(&["merge-base", BASE_REF, "HEAD"])? else {
        return Ok(None);
    };
    run(&["show", &format!("{base}:{ALLOWLIST}")])
}

pub(crate) fn summarize(found: &[Found]) -> Vec<String> {
    let mut counts: BTreeMap<(&str, &str), usize> = BTreeMap::new();
    for site in found {
        let crate_name = site.path.split('/').next().unwrap_or("");
        *counts.entry((crate_name, site.family.name())).or_default() += 1;
    }
    let mut lines: Vec<String> = counts
        .into_iter()
        .map(|((krate, family), count)| format!("{krate} {family} {count}"))
        .collect();
    lines.push(format!("total {}", found.len()));
    lines
}

pub(crate) fn run(args: &[String]) -> Result<(), String> {
    let (print, summary) = match args {
        [] => (false, false),
        [flag] if flag == "--print" => (true, false),
        [flag] if flag == "--summary" => (false, true),
        [flag] if flag == "--rewrite-moves" => return rewrite(false),
        [flag, strict] if flag == "--rewrite-moves" && strict == "--fail-if-rewritten" => {
            return rewrite(true)
        }
        [flag, ..] => return Err(format!("unknown flag '{flag}'\n{USAGE}")),
    };
    let repo_root = crate::repo_root()?;
    let start = Instant::now();
    let found = scan(&repo_root)?;
    if summary {
        for line in summarize(&found) {
            println!("{line}");
        }
        return Ok(());
    }
    if print {
        for site in &found {
            println!("{}", allowlist::render(site, SEED_REASON));
        }
        return Ok(());
    }
    let text = std::fs::read_to_string(repo_root.join(ALLOWLIST))
        .map_err(|e| format!("reading {ALLOWLIST}: {e}"))?;
    let errors = allowlist::check(
        &found,
        &text,
        base_allowlist_with(&repo_root, "git")?.as_deref(),
    );
    if errors.is_empty() {
        println!(
            "alloc-lint: {} allowlisted sites, none new, none stale ({:.1}s)",
            found.len(),
            start.elapsed().as_secs_f64()
        );
        Ok(())
    } else {
        for error in &errors {
            eprintln!("{error}");
        }
        Err(format!("alloc-lint: {} problems — see above", errors.len()))
    }
}

fn rewrite(fail_if_rewritten: bool) -> Result<(), String> {
    let repo_root = crate::repo_root()?;
    let path = repo_root.join(ALLOWLIST);
    let text = std::fs::read_to_string(&path).map_err(|e| format!("reading {ALLOWLIST}: {e}"))?;
    let (rewritten, moved) = moves::rewrite_moves(&scan(&repo_root)?, &text);
    for entry in &moved {
        println!(
            "alloc-lint: moved {} -> {}: {}",
            entry.from, entry.to, entry.snippet
        );
    }
    if moved.is_empty() {
        return Ok(());
    }
    std::fs::write(&path, rewritten).map_err(|e| format!("writing {ALLOWLIST}: {e}"))?;
    if fail_if_rewritten {
        return Err(format!(
            "alloc-lint rewrote {} moved entries in {ALLOWLIST}; commit the rewrite",
            moved.len()
        ));
    }
    Ok(())
}
