use super::support::*;
use super::*;

fn landing(commits: &[(&str, &str)]) -> (Repo, String) {
    let repo = Repo::new();
    for (path, content) in commits {
        commit_file(repo.path(), path, content);
    }
    repo.publish_main();
    let tree = git_in(repo.path(), &["rev-parse", "origin/main^{tree}"]);
    (repo, tree)
}

#[test]
fn the_landed_tree_matches_full_and_abbreviated_shas() {
    let (repo, tree) = landing(&[("a", "a")]);

    for expected in [tree.as_str(), &tree[..MIN_TREE_DIGITS]] {
        let (line, code) = expect_tree(repo.path(), "main", expected).unwrap();
        assert_eq!(code, 0);
        assert_eq!(line, format!("tree matches: origin/main {tree}"));
    }
}

#[test]
fn another_merge_in_between_changes_the_tree_and_fails_the_check() {
    let (repo, tree) = landing(&[("a", "a")]);
    commit_file(repo.path(), "other", "other");
    repo.publish_main();

    let (line, code) = expect_tree(repo.path(), "main", &tree).unwrap();

    assert_eq!(code, EXIT_INTRODUCED);
    assert!(line.starts_with("tree differs: origin/main "));
    assert!(line.ends_with("rerun the batch"));
}

#[test]
fn an_unknown_base_is_an_error() {
    let (repo, tree) = landing(&[]);

    assert!(expect_tree(repo.path(), "nope", &tree).is_err());
}
