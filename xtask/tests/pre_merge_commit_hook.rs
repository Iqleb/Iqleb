#![cfg(unix)]

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::common::write_executable;

fn hooks_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../.githooks")
}

fn hook() -> PathBuf {
    hooks_dir().join("pre-merge-commit")
}

fn git(dir: &Path, args: &[&str]) -> std::process::Output {
    Command::new("git")
        .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
        .args(args)
        .current_dir(dir)
        .stdin(Stdio::null())
        .output()
        .expect("run git")
}

fn commit_file(dir: &Path, name: &str) {
    std::fs::write(dir.join(name), name).unwrap();
    assert!(git(dir, &["add", name]).status.success());
    assert!(git(dir, &["commit", "-q", "-m", name]).status.success());
}

fn stub_gate_repo(gate_exit: i32) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let repo = dir.path().join("repo");
    let hooks = dir.path().join("hooks");
    std::fs::create_dir_all(&repo).unwrap();
    std::fs::create_dir_all(&hooks).unwrap();
    write_executable(
        &hooks.join("pre-merge-commit"),
        std::fs::read(hook()).unwrap(),
    );
    write_executable(
        &hooks.join("pre-commit"),
        format!(
            "#!/bin/sh\necho gate >> \"{}/gate.log\"\nexit {gate_exit}\n",
            dir.path().display()
        ),
    );
    assert!(git(&repo, &["init", "-q", "-b", "main"]).status.success());
    commit_file(&repo, "base");
    assert!(git(&repo, &["checkout", "-q", "-b", "topic"])
        .status
        .success());
    commit_file(&repo, "topic");
    assert!(git(&repo, &["checkout", "-q", "main"]).status.success());
    commit_file(&repo, "main-only");
    assert!(git(&repo, &["checkout", "-q", "topic"]).status.success());
    git(
        &repo,
        &["config", "core.hooksPath", hooks.to_str().unwrap()],
    );
    (dir, repo)
}

fn gate_runs(dir: &Path) -> usize {
    std::fs::read_to_string(dir.join("gate.log"))
        .unwrap_or_default()
        .lines()
        .count()
}

fn merge_with_stub_gate(gate_exit: i32) -> (bool, String, usize) {
    let (dir, repo) = stub_gate_repo(gate_exit);
    let merge = git(&repo, &["merge", "--no-ff", "-m", "merge", "main"]);
    let parents = git(&repo, &["rev-list", "--parents", "-n1", "HEAD"]);
    let parent_count = String::from_utf8_lossy(&parents.stdout)
        .split_whitespace()
        .count()
        - 1;
    let log = std::fs::read_to_string(dir.path().join("gate.log")).unwrap_or_default();
    (merge.status.success(), log, parent_count)
}

#[test]
fn the_pre_merge_commit_hook_is_executable() {
    let mode = std::fs::metadata(hook()).unwrap().permissions().mode();
    assert_ne!(mode & 0o111, 0, "git skips a hook without an execute bit");
}

#[test]
fn the_pre_merge_commit_hook_delegates_to_pre_commit() {
    let body = std::fs::read_to_string(hook()).unwrap();
    assert!(body.starts_with("#!/bin/sh\n"));
    assert!(body.contains("exec \"$(dirname \"$0\")/pre-commit\" \"$@\""));
    assert!(hooks_dir().join("pre-commit").is_file());
}

#[test]
fn a_clean_merge_aborts_when_the_gate_fails() {
    let (merged, log, parents) = merge_with_stub_gate(1);
    assert!(!merged);
    assert_eq!(log.lines().count(), 1);
    assert_eq!(parents, 1, "no merge commit may be created");
}

#[test]
fn a_clean_merge_commits_when_the_gate_passes() {
    let (merged, log, parents) = merge_with_stub_gate(0);
    assert!(merged);
    assert_eq!(log.lines().count(), 1);
    assert_eq!(parents, 2);
}

#[test]
fn a_no_commit_merge_runs_no_gate_and_abort_cleans_up() {
    let (dir, repo) = stub_gate_repo(1);
    let merge = git(&repo, &["merge", "--no-ff", "--no-commit", "main"]);
    assert!(merge.status.success());
    assert!(git(&repo, &["rev-parse", "-q", "--verify", "MERGE_HEAD"])
        .status
        .success());
    assert_eq!(gate_runs(dir.path()), 0);
    assert!(git(&repo, &["merge", "--abort"]).status.success());
    assert_eq!(gate_runs(dir.path()), 0);
    assert!(!git(&repo, &["rev-parse", "-q", "--verify", "MERGE_HEAD"])
        .status
        .success());
}

#[test]
fn merge_tree_write_tree_runs_no_gate() {
    let version = git(Path::new("."), &["--version"]);
    let text = String::from_utf8_lossy(&version.stdout).into_owned();
    let mut numbers = text
        .split_whitespace()
        .nth(2)
        .unwrap_or("0.0")
        .split('.')
        .filter_map(|part| part.parse::<u32>().ok());
    let (major, minor) = (numbers.next().unwrap_or(0), numbers.next().unwrap_or(0));
    if (major, minor) < (2, 38) {
        eprintln!("skipping: git merge-tree --write-tree needs git 2.38, found {text}");
        return;
    }
    let (dir, repo) = stub_gate_repo(1);
    let merged = git(&repo, &["merge-tree", "--write-tree", "HEAD", "main"]);
    assert!(merged.status.success());
    assert_eq!(String::from_utf8_lossy(&merged.stdout).trim().len(), 40);
    assert_eq!(gate_runs(dir.path()), 0);
}

#[test]
fn the_contributor_docs_name_the_hook_free_trial_merge() {
    for doc in ["../CONTRIBUTING.md", "../docs/contributing/workflow.md"] {
        let body =
            std::fs::read_to_string(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(doc)).unwrap();
        for needle in [
            "git merge-tree --write-tree",
            "git merge --no-ff --no-commit",
            "git merge --abort",
            "2.38",
        ] {
            assert!(body.contains(needle), "{doc} must name `{needle}`");
        }
    }
}
