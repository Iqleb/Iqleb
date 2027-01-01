use std::collections::BTreeSet;
use std::path::Path;
use std::process::Command;

const PR_TEXT_ENV: &str = "IQLEB_PR_TEXT";

const USAGE: &str = "\
usage: cargo xtask lock-packages

  Compares Cargo.lock with the merge base of HEAD and origin/main (or main),
  so a later fetch changes nothing, and prints the packages the branch adds
  and removes, as `+ name version` and `- name version`. It prints
  `SKIP: Cargo.lock unchanged` and succeeds when the two are identical.

  It fails when a package name that the merge base lacks is added, unless
  a line starting with `DECISION:` and naming the decision is present in a
  commit message in origin/main..HEAD or in the file named by IQLEB_PR_TEXT
  (the PR body saved to a file). A new version of a package main already has is
  printed but does not need a decision. Local state only; no network.";

type Packages = BTreeSet<(String, String)>;

fn quoted(line: &str, key: &str) -> Option<String> {
    line.strip_prefix(key)?
        .strip_prefix('"')?
        .strip_suffix('"')
        .map(str::to_string)
}

fn packages(lock: &str) -> Packages {
    let mut found = BTreeSet::new();
    let mut name = None;
    for line in lock.lines() {
        if line == "[[package]]" {
            name = None;
        } else if let Some(value) = quoted(line, "name = ") {
            name = Some(value);
        } else if let Some(version) = quoted(line, "version = ") {
            if let Some(name) = name.take() {
                found.insert((name, version));
            }
        }
    }
    found
}

fn has_decision(text: &str) -> bool {
    text.lines().any(|line| {
        line.trim_start()
            .strip_prefix("DECISION:")
            .is_some_and(|rest| !rest.trim().is_empty())
    })
}

fn git(repo_root: &Path, args: &[&str]) -> Result<String, String> {
    let output = Command::new("git")
        .current_dir(repo_root)
        .args(args)
        .stdin(std::process::Stdio::null())
        .output()
        .map_err(|e| format!("failed to run git: {e}"))?;
    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    } else {
        Err(format!(
            "git {} failed: {}",
            args.join(" "),
            String::from_utf8_lossy(&output.stderr).trim()
        ))
    }
}

fn base_commit(repo_root: &Path) -> Result<String, String> {
    let main = ["origin/main", "main"]
        .into_iter()
        .find(|base| git(repo_root, &["rev-parse", "--verify", "--quiet", base]).is_ok())
        .ok_or_else(|| "neither origin/main nor main resolves locally".to_string())?;
    git(repo_root, &["merge-base", main, "HEAD"]).map(|sha| sha.trim().to_string())
}

pub(crate) fn run(args: &[String]) -> Result<(), String> {
    if args.iter().any(|a| a == "--help" || a == "-h") {
        println!("{USAGE}");
        return Ok(());
    }
    if !args.is_empty() {
        return Err("lock-packages takes no arguments".to_string());
    }
    let repo_root = &crate::repo_root()?;
    let base = base_commit(repo_root)?;
    let before = git(repo_root, &["show", &format!("{base}:Cargo.lock")])?;
    let after = std::fs::read_to_string(repo_root.join("Cargo.lock"))
        .map_err(|e| format!("reading Cargo.lock: {e}"))?;
    if before == after {
        println!("SKIP: Cargo.lock unchanged");
        return Ok(());
    }
    let (old, new) = (packages(&before), packages(&after));
    let old_names: BTreeSet<&str> = old.iter().map(|(name, _)| name.as_str()).collect();
    for (name, version) in new.difference(&old) {
        println!("+ {name} {version}");
    }
    for (name, version) in old.difference(&new) {
        println!("- {name} {version}");
    }
    let added: Vec<&str> = new
        .difference(&old)
        .map(|(name, _)| name.as_str())
        .filter(|name| !old_names.contains(name))
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    if added.is_empty() {
        return Ok(());
    }
    let mut texts = vec![git(
        repo_root,
        &["log", "--format=%B", &format!("{base}..HEAD")],
    )?];
    if let Some(path) = std::env::var_os(PR_TEXT_ENV) {
        texts.push(
            std::fs::read_to_string(&path).map_err(|e| {
                format!("reading {PR_TEXT_ENV} file {}: {e}", path.to_string_lossy())
            })?,
        );
    }
    if texts.iter().any(|text| has_decision(text)) {
        return Ok(());
    }
    Err(format!(
        "Cargo.lock adds {} with no `DECISION:` line. Record the decision on the issue first \
         (docs/engineering/dependency-policy.md, rule 7), then add a line `DECISION: <crate and \
         link to the issue comment>` to a commit message or to the PR body file named by \
         {PR_TEXT_ENV}.",
        added.join(", ")
    ))
}
