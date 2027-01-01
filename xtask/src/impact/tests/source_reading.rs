use super::sources::{at_commit, in_work_tree};
use super::support::git;

#[test]
fn a_commit_and_the_work_tree_give_their_own_sources() {
    let folder = tempfile::tempdir().unwrap();
    let root = folder.path();
    let write = |path: &str, text: &str| std::fs::write(root.join(path), text).unwrap();
    git(root, &["init", "-q"]);
    std::fs::create_dir(root.join("a b")).unwrap();
    let large = "fn large() {}\n".repeat(20_000);
    write("a b/\u{e9}.rs", "one\r\ntwo");
    write("gone.rs", "gone");
    write("large.rs", &large);
    write("empty.rs", "");
    write("notes.md", "notes");
    write(".gitignore", "ignored.rs\n");
    git(root, &["add", "-A"]);
    git(root, &["commit", "-q", "-m", "first"]);
    std::fs::remove_file(root.join("gone.rs")).unwrap();
    write("empty.rs", "changed");
    write("new.rs", "new");
    write("ignored.rs", "ignored");

    let committed = at_commit(&root.join("a b"), "HEAD").unwrap();
    let expected = [
        ("a b/\u{e9}.rs", "one\ntwo"),
        ("empty.rs", ""),
        ("gone.rs", "gone"),
        ("large.rs", large.as_str()),
    ];
    assert!(committed
        .iter()
        .map(|(p, t)| (p.as_str(), t.as_str()))
        .eq(expected));

    let current = in_work_tree(root).unwrap();
    let expected = [
        ("a b/\u{e9}.rs", "one\ntwo"),
        ("empty.rs", "changed"),
        ("large.rs", large.as_str()),
        ("new.rs", "new"),
    ];
    assert!(current
        .iter()
        .map(|(p, t)| (p.as_str(), t.as_str()))
        .eq(expected));
}

#[test]
fn an_unknown_commit_is_an_error() {
    let folder = tempfile::tempdir().unwrap();
    git(folder.path(), &["init", "-q"]);
    let error = at_commit(folder.path(), "missing").unwrap_err();
    assert!(error.starts_with("git ls-tree"), "{error}");
}
