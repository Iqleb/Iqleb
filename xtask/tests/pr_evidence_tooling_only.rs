use std::path::Path;
use std::process::{Command, Stdio};

use sha2::{Digest, Sha256};

use crate::common::git::git;

fn commit_file(dir: &Path, name: &str, on_main: bool) {
    let path = dir.join(name);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let text = match std::fs::read_to_string(&path) {
        Ok(old) if on_main => format!("{old}main\n"),
        Ok(old) => format!("topic\n{old}"),
        Err(_) => format!("{}\n", ["x"; 20].join("\n")),
    };
    std::fs::write(path, text).unwrap();
    git(dir, &["add", name]);
    git(dir, &["commit", "-q", "-m", name]);
}

fn verdict_after(pr_file: &str, upstream_file: &str, after_run: Option<&str>) -> String {
    verdict_with(pr_file, upstream_file, after_run, false)
}

fn verdict_with(
    pr_file: &str,
    upstream_file: &str,
    after_run: Option<&str>,
    edit_merge: bool,
) -> String {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("repo");
    std::fs::create_dir_all(root.join("xtask")).unwrap();
    git(&root, &["init", "-q", "-b", "main"]);
    commit_file(&root, "base", true);
    commit_file(&root, "tooling/a.txt", true);
    git(&root, &["update-ref", "refs/remotes/origin/main", "HEAD"]);
    git(&root, &["checkout", "-q", "-b", "topic"]);
    commit_file(&root, pr_file, false);
    let head = git(&root, &["rev-parse", "HEAD"]);
    let tree = git(&root, &["rev-parse", "HEAD^{tree}"]);
    let base = git(&root, &["rev-parse", "origin/main"]);
    let digest = Sha256::digest(root.to_string_lossy().as_bytes());
    let key: String = digest.iter().take(6).map(|b| format!("{b:02x}")).collect();
    std::fs::write(
        root.join(".git").join(format!("iqleb-preflight-{key}.txt")),
        format!("HEAD {head}\nTREE {tree}\nBASE {base}\nDIRTY no\n---\nPASS  fmt  (0.1s)\nPASS  clippy  (0.1s)\nPASS  test  (0.1s)\nPASS  ipc-contract  (0.1s)\nPASS  api-surface  (0.1s)\nPASS  typecheck  (0.1s)\nPASS  frontend  (0.1s)\nPASS  gui-smoke  (0.1s)\nPASS  other-platform  (0.1s)\n"),
    )
    .unwrap();
    git(&root, &["checkout", "-q", "main"]);
    commit_file(&root, upstream_file, true);
    let moved = git(&root, &["rev-parse", "HEAD"]);
    git(&root, &["update-ref", "refs/remotes/origin/main", &moved]);
    git(&root, &["checkout", "-q", "topic"]);
    if edit_merge {
        git(&root, &["merge", "-q", "--no-ff", "--no-commit", "main"]);
        std::fs::write(root.join("tooling/edited.txt"), "edited\n").unwrap();
        git(&root, &["add", "tooling/edited.txt"]);
        git(&root, &["commit", "-q", "-m", "merge"]);
    } else {
        git(&root, &["merge", "-q", "--no-ff", "-m", "merge", "main"]);
    }
    if let Some(name) = after_run {
        commit_file(&root, name, false);
    }
    let output = Command::new(env!("CARGO_BIN_EXE_xtask"))
        .arg("pr-evidence")
        .env("CARGO_MANIFEST_DIR", root.join("xtask"))
        .current_dir(&root)
        .stdin(Stdio::null())
        .output()
        .expect("run xtask");
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .find(|line| line.starts_with("PREFLIGHT ON THE FINAL HEAD: "))
        .expect("verdict line")
        .to_string()
}

#[test]
fn a_clean_non_overlapping_merge_into_a_tooling_only_pr_is_accepted() {
    assert_eq!(
        verdict_after("tooling/a.txt", "tooling/b.txt", None),
        "PREFLIGHT ON THE FINAL HEAD: yes (tooling-only PR; 1 merge(s) of origin/main since the full run touch no file of this PR)"
    );
}

#[test]
fn a_product_path_in_the_pr_keeps_no() {
    let line = verdict_after("core/a.rs", "tooling/b.txt", None);
    assert!(
        line.contains("NO (") && line.contains("the PR touches core/a.rs"),
        "{line}"
    );
}

#[test]
fn a_hot_file_in_the_pr_keeps_no() {
    let line = verdict_after(".github/workflows/ci.yml", "tooling/b.txt", None);
    assert!(
        line.contains("the PR touches .github/workflows/ci.yml"),
        "{line}"
    );
}

#[test]
fn the_shipped_notices_in_the_pr_keep_no() {
    let line = verdict_after("THIRD-PARTY-NOTICES.md", "tooling/b.txt", None);
    assert!(
        line.contains("the PR touches THIRD-PARTY-NOTICES.md"),
        "{line}"
    );
}

#[test]
fn a_non_merge_commit_after_the_run_keeps_no() {
    let line = verdict_after("tooling/a.txt", "tooling/b.txt", Some("tooling/c.txt"));
    assert!(line.contains("is not a merge of origin/main"), "{line}");
}

#[test]
fn main_changing_a_file_of_the_pr_keeps_no() {
    let line = verdict_after("tooling/a.txt", "tooling/a.txt", None);
    assert!(line.contains("origin/main changed tooling/a.txt"), "{line}");
}

#[test]
fn a_merge_edited_after_the_replay_keeps_no() {
    let line = verdict_with("tooling/a.txt", "tooling/b.txt", None, true);
    assert!(line.contains("conflicted or was edited"), "{line}");
}
