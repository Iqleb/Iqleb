use super::super::merging_main::{announced_heads, gate_paths};
use super::git_fixture::git_in as git;

fn topic_beside_a_moved_main() -> (tempfile::TempDir, String) {
    let repo = tempfile::tempdir().unwrap();
    let commit = |file: &str| {
        std::fs::write(repo.path().join(file), file).unwrap();
        git(repo.path(), &["add", file]);
        git(repo.path(), &["commit", "--quiet", "-m", file]);
    };
    git(repo.path(), &["init", "--quiet", "-b", "main"]);
    commit("base.rs");
    git(repo.path(), &["checkout", "--quiet", "-b", "topic"]);
    commit("own.md");
    git(repo.path(), &["checkout", "--quiet", "main"]);
    commit("main.rs");
    git(repo.path(), &["checkout", "--quiet", "topic"]);
    git(
        repo.path(),
        &["merge", "--quiet", "--no-ff", "--no-commit", "main"],
    );
    let head = git(repo.path(), &["rev-parse", "main"]);
    (repo, head)
}

#[test]
fn a_merge_of_main_is_judged_by_the_paths_that_differ_from_main() {
    let (repo, main) = topic_beside_a_moved_main();
    git(
        repo.path(),
        &["update-ref", "refs/remotes/origin/main", "main"],
    );
    for announced in [vec![], vec![main]] {
        let gate = gate_paths(repo.path(), &announced);
        assert_eq!(gate.paths, ["own.md"]);
        assert_eq!(gate.present, ["own.md"]);
        assert!(gate.linted.is_empty());
        assert!(!gate.merging);
    }
}

#[test]
fn test_targets_that_main_changed_are_linted_beside_a_source_change_of_the_branch() {
    let (repo, main) = topic_beside_a_moved_main();
    git(
        repo.path(),
        &["update-ref", "refs/remotes/origin/main", "main"],
    );
    for own in ["Cargo.toml", "own.rs"] {
        std::fs::write(repo.path().join(own), "own").unwrap();
        git(repo.path(), &["add", own]);
        let gate = gate_paths(repo.path(), std::slice::from_ref(&main));
        assert!(gate.paths.contains(&own.to_string()));
        assert!(!gate.paths.contains(&"main.rs".to_string()));
        assert!(gate.linted.contains(&"main.rs".to_string()));
        assert!(gate.linted.contains(&own.to_string()));
        git(repo.path(), &["rm", "--quiet", "--cached", own]);
    }
}

#[test]
fn a_merge_of_anything_else_is_judged_by_everything_it_stages() {
    let (repo, other) = topic_beside_a_moved_main();
    git(
        repo.path(),
        &["update-ref", "refs/remotes/origin/main", "main~1"],
    );
    let unknown = gate_paths(repo.path(), &[]);
    assert_eq!(unknown.paths, ["main.rs"]);
    assert!(unknown.merging);
    assert!(gate_paths(repo.path(), &[other.clone(), other]).merging);
}

#[test]
fn the_merged_heads_come_from_the_variables_that_git_sets() {
    let names = ["PATH", "GITHEAD_abc", "GITHEAD_def"].map(std::ffi::OsString::from);
    assert_eq!(announced_heads(names.into_iter()), ["abc", "def"]);
}
