use std::path::Path;
use std::process::{Command, Stdio};

use super::*;

pub(super) fn pinned_base(repo_root: &Path) -> Result<String, String> {
    pinned_base_with(repo_root, "git")
}

pub(super) fn pinned_base_with(repo_root: &Path, git: &str) -> Result<String, String> {
    for reference in ["origin/main", "main"] {
        if let Some(sha) = rev_parse(repo_root, git, &format!("{reference}^{{commit}}"))? {
            return Ok(sha);
        }
    }
    Err("neither origin/main nor main resolves locally".to_string())
}

pub(super) fn merged_base(repo_root: &Path, base: &str) -> Result<String, String> {
    let output = Command::new("git")
        .current_dir(repo_root)
        .args(["merge-base", "--all", "origin/main", "HEAD"])
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("failed to run git merge-base: {e}"))?;
    let merged = String::from_utf8_lossy(&output.stdout);
    let merged: Vec<&str> = merged.lines().collect();
    rev_parse(repo_root, "git", &format!("{base}^{{commit}}"))?
        .filter(|sha| merged.contains(&sha.as_str()))
        .ok_or_else(|| {
            format!(
                "--base {base} is not the newest origin/main commit in HEAD (found: {}); \
                 merge origin/main and pass the commit that was merged",
                merged.join(", ")
            )
        })
}

fn rev_parse(repo_root: &Path, git: &str, spec: &str) -> Result<Option<String>, String> {
    let output = Command::new(git)
        .current_dir(repo_root)
        .args(["rev-parse", "--verify", "--quiet", spec])
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("could not start {git}: {e}"))?;
    Ok(output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).trim().to_string()))
}

pub(super) fn check_merged_branch(repo_root: &Path, base: &str) -> Result<(), String> {
    check_merged(repo_root, base)?;
    check_staged_guard(repo_root, base)
}

pub(super) fn check_staged_guard(repo_root: &Path, base: &str) -> Result<(), String> {
    let output = Command::new("node")
        .current_dir(repo_root)
        .args(["scripts/ci/staged-guard.mjs", "--base", base])
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("failed to run staged-guard: {e}"))?;
    if output.status.success() {
        return Ok(());
    }
    Err(String::from_utf8_lossy(&output.stderr)
        .trim_end()
        .to_string())
}

pub(super) fn check_merged(repo_root: &Path, base: &str) -> Result<(), String> {
    if !git_ref_exists(repo_root, "git", "origin/main")? {
        return Err(
            "--merged couldn't resolve origin/main locally; run `git fetch origin` and retry"
                .to_string(),
        );
    }
    let status = Command::new("git")
        .current_dir(repo_root)
        .args(["merge-base", "--is-ancestor", base, "HEAD"])
        .stdin(Stdio::null())
        .status()
        .map_err(|e| format!("failed to run git merge-base: {e}"))?;
    if !status.success() {
        return Err(
            "origin/main is not merged into HEAD — rebase or merge main in first \
             (CONTRIBUTING.md: run the checklist on the merged tree)"
                .to_string(),
        );
    }
    let porcelain = Command::new("git")
        .current_dir(repo_root)
        .args(["status", "--porcelain=v1", "--untracked-files=normal"])
        .output()
        .map_err(|e| format!("failed to run git status: {e}"))?;
    if !porcelain.status.success() {
        return Err("git status failed while checking for a clean tree".to_string());
    }
    let text = String::from_utf8_lossy(&porcelain.stdout);
    let dirty: Vec<&str> = text.lines().collect();
    if dirty.is_empty() {
        Ok(())
    } else {
        let shown: Vec<&str> = dirty
            .iter()
            .take(5)
            .map(|line| line.get(3..).unwrap_or(line))
            .collect();
        Err(format!(
            "--merged requires a clean committed tree (commit or stash first); \
             {} uncommitted or untracked path(s), first: {}",
            dirty.len(),
            shown.join(", ")
        ))
    }
}

pub(super) fn git_ref_exists(repo_root: &Path, git: &str, reference: &str) -> Result<bool, String> {
    rev_parse(repo_root, git, reference).map(|sha| sha.is_some())
}

pub(super) fn changed_since_main(repo_root: &Path, base: &str) -> Result<Vec<String>, String> {
    changed_paths(repo_root, base, "--diff-filter=d")
}

pub(super) fn changed_with_deleted_and_untracked(
    repo_root: &Path,
    base: &str,
) -> Result<Vec<String>, String> {
    let mut paths = changed_paths(repo_root, base, "--diff-filter=ACDMRTUXB")?;
    let untracked = Command::new("git")
        .current_dir(repo_root)
        .args(["ls-files", "--others", "--exclude-standard", "-z"])
        .output()
        .map_err(|e| format!("failed to run git ls-files: {e}"))?;
    if !untracked.status.success() {
        return Err("git ls-files failed".to_string());
    }
    paths.extend(nul_separated(&untracked.stdout));
    Ok(paths)
}

pub(super) fn changed_paths(
    repo_root: &Path,
    base: &str,
    filter: &str,
) -> Result<Vec<String>, String> {
    let output = Command::new("git")
        .current_dir(repo_root)
        .args([
            "diff",
            "--name-only",
            "-z",
            "--no-renames",
            filter,
            base,
            "--",
        ])
        .output()
        .map_err(|e| format!("failed to run git diff: {e}"))?;
    if !output.status.success() {
        return Err(format!("git diff against {base} failed"));
    }
    Ok(nul_separated(&output.stdout))
}

pub(super) fn touches_mockdata<'a>(paths: impl Iterator<Item = &'a str>) -> bool {
    paths
        .map(str::trim)
        .any(|p| p.starts_with("tools/mockdata/") || p.starts_with("data/test_datasets/"))
}

pub(super) fn uv_available(repo_root: &Path, uv: &str) -> Result<bool, String> {
    let mut command = Command::new(uv);
    command.current_dir(repo_root).arg("--version");
    Ok(probe_output(command)?.is_some_and(|output| output.status.success()))
}

pub(super) fn mockdata_uv_skip(available: Result<bool, String>) -> Result<Option<String>, String> {
    available.map(|available| {
        (!available).then(|| {
            "uv not on PATH — run `uv run --project tools/mockdata --locked pytest` by hand"
                .to_string()
        })
    })
}

pub(super) fn touches_manifest<'a>(paths: impl Iterator<Item = &'a str>) -> bool {
    paths.map(str::trim).any(|p| {
        p == "Cargo.lock" || p == "deny.toml" || p == "Cargo.toml" || p.ends_with("/Cargo.toml")
    })
}
