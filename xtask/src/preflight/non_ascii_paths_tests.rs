use super::tests::git_fixture::git_in;
use super::*;

mod new_helpers;

const AWKWARD_NAMES: &[&str] = &[
    "docs/café.md",
    "docs/with space.md",
    "docs/emoji-😀.md",
    "docs/quote\"d.md",
    "docs/back\\slash.md",
    "docs/tab\tname.md",
    "data/test_datasets/é.csv",
    "core/src/é.rs",
];

fn portable_names() -> Vec<&'static str> {
    AWKWARD_NAMES
        .iter()
        .copied()
        .filter(|name| !cfg!(windows) || !name.contains(['"', '\\', '\t']))
        .collect()
}

fn write_file(root: &Path, name: &str, content: &str) {
    let path = root.join(name);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, content).unwrap();
}

fn base_repo() -> tempfile::TempDir {
    let repo = tempfile::tempdir().unwrap();
    git_in(repo.path(), &["init", "--quiet"]);
    write_file(repo.path(), "tracked.txt", "a\n");
    git_in(repo.path(), &["add", "."]);
    git_in(repo.path(), &["commit", "--quiet", "-m", "base"]);
    git_in(
        repo.path(),
        &["update-ref", "refs/remotes/origin/main", "HEAD"],
    );
    repo
}

fn repo_with_lint_scripts() -> tempfile::TempDir {
    let repo = base_repo();
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../scripts/ci");
    for script in [
        "docs-lint.mjs",
        "classify-changes.mjs",
        "path-claims.mjs",
        "illustrative-doc-paths.txt",
    ] {
        write_file(
            repo.path(),
            &format!("scripts/ci/{script}"),
            &std::fs::read_to_string(source.join(script)).unwrap(),
        );
    }
    repo
}

#[test]
fn changed_since_main_returns_the_real_names() {
    let repo = base_repo();
    let names = portable_names();
    for name in &names {
        write_file(repo.path(), name, "x\n");
    }
    git_in(repo.path(), &["add", "."]);
    git_in(repo.path(), &["commit", "--quiet", "-m", "names"]);
    let mut expected: Vec<String> = names.iter().map(|name| name.to_string()).collect();
    expected.sort();
    let mut actual = changed_since_main(repo.path(), "origin/main").unwrap();
    actual.sort();
    assert_eq!(actual, expected);
}

#[test]
fn staged_files_return_the_real_names() {
    let repo = base_repo();
    let names = portable_names();
    for name in &names {
        write_file(repo.path(), name, "x\n");
    }
    git_in(repo.path(), &["add", "."]);
    let mut expected: Vec<String> = names.iter().map(|name| name.to_string()).collect();
    expected.sort();
    let mut actual = staged_files_in(repo.path(), None);
    actual.sort();
    assert_eq!(actual, expected);
}

#[test]
fn touches_mockdata_sees_a_non_ascii_fixture() {
    assert!(touches_mockdata(["data/test_datasets/é.csv"].into_iter()));
    assert!(touches_mockdata(["tools/mockdata/é.py"].into_iter()));
    assert!(!touches_mockdata(["docs/é.md"].into_iter()));
}

#[test]
fn changed_non_ascii_fixture_is_seen_by_the_mockdata_decision() {
    let repo = base_repo();
    write_file(repo.path(), "data/test_datasets/é.csv", "a,b\n");
    git_in(repo.path(), &["add", "-f", "."]);
    git_in(repo.path(), &["commit", "--quiet", "-m", "fixture"]);
    let changed = changed_since_main(repo.path(), "origin/main").unwrap();
    assert!(touches_mockdata(changed.iter().map(String::as_str)));
}

#[test]
fn docs_lint_fails_a_changed_non_ascii_document() {
    let repo = repo_with_lint_scripts();
    git_in(repo.path(), &["add", "."]);
    git_in(repo.path(), &["commit", "--quiet", "-m", "scripts"]);
    git_in(
        repo.path(),
        &["update-ref", "refs/remotes/origin/main", "HEAD"],
    );
    write_file(repo.path(), "docs/café.md", "trailing  \n");
    git_in(repo.path(), &["add", "."]);
    git_in(repo.path(), &["commit", "--quiet", "-m", "doc"]);
    let changed = changed_since_main(repo.path(), "origin/main").unwrap();
    assert_eq!(changed, ["docs/café.md"]);
    let error = run_docs_lint(repo.path(), &changed).unwrap_err();
    assert!(error.contains("exited with code 1"), "{error}");
}

#[test]
fn docs_lint_refuses_a_path_it_cannot_carry_on_one_line() {
    let repo = repo_with_lint_scripts();
    let error = run_docs_lint(repo.path(), &["docs/a\nb.md".to_string()]).unwrap_err();
    assert!(error.contains("newline"), "{error}");
}

#[test]
fn docs_only_classification_refuses_a_name_with_a_newline() {
    let repo = repo_with_lint_scripts();
    assert!(classify_docs_only(repo.path(), &["a.md".to_string()]));
    assert!(!classify_docs_only(
        repo.path(),
        &["a.md\nb.md".to_string()]
    ));
}

#[test]
fn fast_docs_lint_accepts_a_staged_set_that_only_deletes_documents() {
    let repo = repo_with_lint_scripts();
    write_file(repo.path(), "old.md", "x\n");
    git_in(repo.path(), &["add", "."]);
    git_in(repo.path(), &["commit", "--quiet", "-m", "doc"]);
    git_in(repo.path(), &["rm", "--quiet", "old.md"]);
    assert!(staged_present_files(repo.path()).is_empty());
    assert!(run_docs_lint_present(repo.path(), &[]).is_ok());
}
