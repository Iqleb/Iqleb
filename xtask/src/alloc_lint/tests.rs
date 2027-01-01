use super::sites::{find_sites, Family};
use super::*;

mod allowlist_rules;
mod bounded_forms;
mod exempt_forms;
mod flagged_forms;
mod git_spawn_errors;
mod layout_forms;
mod move_rewrites;
mod new_families;
mod pinned_guards;

fn unbounded(source: &str) -> Vec<Family> {
    find_sites(&lexer::lex(source))
        .into_iter()
        .filter(|site| !site.bounded)
        .map(|site| site.family)
        .collect()
}

fn all_sites(source: &str) -> Vec<(Family, bool)> {
    find_sites(&lexer::lex(source))
        .into_iter()
        .map(|site| (site.family, site.bounded))
        .collect()
}

fn tree(files: &[(&str, &str)]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    for root in ROOTS {
        std::fs::create_dir_all(dir.path().join(root)).unwrap();
    }
    for (path, body) in files {
        let full = dir.path().join(path);
        std::fs::create_dir_all(full.parent().unwrap()).unwrap();
        std::fs::write(full, body).unwrap();
    }
    dir
}

fn scanned(files: &[(&str, &str)]) -> Vec<(String, String)> {
    let dir = tree(files);
    scan(dir.path())
        .unwrap()
        .into_iter()
        .map(|f| (f.path, f.snippet))
        .collect()
}

fn found(path: &str, snippet: &str) -> Found {
    Found {
        path: path.to_string(),
        line: 1,
        family: Family::WithCapacity,
        snippet: snippet.to_string(),
    }
}
