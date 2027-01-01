use super::git_fixture::git_in;
use super::*;

#[test]
fn merged_check_refuses_a_missing_origin_main() {
    let repo = tempfile::tempdir().unwrap();
    git_in(repo.path(), &["init", "--quiet"]);

    assert_eq!(
        check_merged(repo.path(), "origin/main").unwrap_err(),
        "--merged couldn't resolve origin/main locally; run `git fetch origin` and retry"
    );
}

fn merged_repo() -> tempfile::TempDir {
    let repo = tempfile::tempdir().unwrap();
    git_in(repo.path(), &["init", "--quiet"]);
    std::fs::write(repo.path().join("tracked.txt"), "a\n").unwrap();
    std::fs::write(repo.path().join(".gitignore"), "ignored.txt\n").unwrap();
    git_in(repo.path(), &["add", "."]);
    git_in(repo.path(), &["commit", "--quiet", "-m", "base"]);
    git_in(
        repo.path(),
        &["update-ref", "refs/remotes/origin/main", "HEAD"],
    );
    repo
}

#[test]
fn merged_check_accepts_a_clean_tree_and_ignored_files() {
    let repo = merged_repo();
    assert!(check_merged(repo.path(), "origin/main").is_ok());
    std::fs::write(repo.path().join("ignored.txt"), "x").unwrap();
    assert!(check_merged(repo.path(), "origin/main").is_ok());
}

#[test]
fn merged_check_refuses_a_modified_tracked_file() {
    let repo = merged_repo();
    std::fs::write(repo.path().join("tracked.txt"), "b\n").unwrap();
    let err = check_merged(repo.path(), "origin/main").unwrap_err();
    assert!(err.contains("clean committed tree") && err.contains("tracked.txt"));
}

#[test]
fn merged_check_refuses_a_staged_change() {
    let repo = merged_repo();
    std::fs::write(repo.path().join("tracked.txt"), "b\n").unwrap();
    git_in(repo.path(), &["add", "tracked.txt"]);
    assert!(check_merged(repo.path(), "origin/main").is_err());
}

#[test]
fn merged_check_refuses_an_untracked_file() {
    let repo = merged_repo();
    std::fs::write(repo.path().join("new.txt"), "x").unwrap();
    let err = check_merged(repo.path(), "origin/main").unwrap_err();
    assert!(err.contains("1 uncommitted") && err.contains("new.txt"));
}

fn guarded_repo() -> tempfile::TempDir {
    let repo = merged_repo();
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    for dir in ["scripts/ci", ".agents/policy"] {
        std::fs::create_dir_all(repo.path().join(dir)).unwrap();
    }
    for file in [
        "scripts/ci/staged-guard.mjs",
        "scripts/ci/protected-paths.mjs",
        "scripts/ci/locked-tests.mjs",
        ".agents/policy/changed-files.mjs",
    ] {
        std::fs::copy(source.join(file), repo.path().join(file)).unwrap();
    }
    git_in(repo.path(), &["add", "."]);
    git_in(repo.path(), &["commit", "--quiet", "-m", "guard"]);
    git_in(
        repo.path(),
        &["update-ref", "refs/remotes/origin/main", "HEAD"],
    );
    repo
}

#[test]
fn merged_branch_check_accepts_a_clean_branch() {
    let repo = guarded_repo();
    std::fs::write(repo.path().join("note.md"), "x\n").unwrap();
    git_in(repo.path(), &["add", "."]);
    git_in(repo.path(), &["commit", "--quiet", "-m", "note"]);
    assert!(check_merged_branch(repo.path(), "origin/main").is_ok());
}

#[test]
fn merged_branch_check_refuses_a_committed_large_file() {
    let repo = guarded_repo();
    std::fs::write(repo.path().join("big.bin"), vec![1u8; 2 << 20]).unwrap();
    git_in(repo.path(), &["add", "."]);
    git_in(repo.path(), &["commit", "--quiet", "-m", "big"]);
    let err = check_merged_branch(repo.path(), "origin/main").unwrap_err();
    assert!(err.contains("big.bin"), "{err}");
}

#[test]
fn merged_branch_check_refuses_a_committed_protected_path() {
    let repo = guarded_repo();
    std::fs::write(repo.path().join("Cargo.lock"), "version = 3\n").unwrap();
    git_in(repo.path(), &["add", "."]);
    git_in(repo.path(), &["commit", "--quiet", "-m", "lock"]);
    let err = check_merged_branch(repo.path(), "origin/main").unwrap_err();
    assert!(
        err.contains("Cargo.lock") && err.contains("stop and ask"),
        "{err}"
    );
}

#[test]
fn merged_branch_check_uses_the_pinned_base_not_a_later_origin_main() {
    let repo = guarded_repo();
    let rev = |reference: &str| git_in(repo.path(), &["rev-parse", reference]);
    let pinned = rev("origin/main");
    git_in(repo.path(), &["checkout", "--quiet", "--detach"]);
    std::fs::write(repo.path().join("moved.txt"), "m\n").unwrap();
    git_in(repo.path(), &["add", "."]);
    git_in(repo.path(), &["commit", "--quiet", "-m", "main moved"]);
    git_in(
        repo.path(),
        &["update-ref", "refs/remotes/origin/main", "HEAD"],
    );
    git_in(repo.path(), &["checkout", "--quiet", "-"]);
    let moved = rev("origin/main");

    assert!(check_merged_branch(repo.path(), &pinned).is_ok());
    let err = check_merged_branch(repo.path(), &moved).unwrap_err();
    assert!(err.contains("origin/main is not merged into HEAD"), "{err}");
}
