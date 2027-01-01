use super::git_fixture::git_in;
use super::*;

#[test]
fn staged_files_in_reads_the_supplied_index_instead_of_the_default_one() {
    let repo = tempfile::tempdir().unwrap();
    let git = |args: &[&str], index: Option<&Path>| {
        let mut command = Command::new("git");
        command.current_dir(repo.path()).args(args);
        if let Some(index) = index {
            command.env("GIT_INDEX_FILE", index);
        }
        assert!(command.status().unwrap().success());
    };
    git(&["init", "--quiet"], None);
    std::fs::write(repo.path().join("NOTE.md"), "hello\n").unwrap();
    std::fs::write(repo.path().join("main.rs"), "fn main() {}\n").unwrap();
    git(&["add", "NOTE.md"], None);
    let selected = repo.path().join("selected.index");
    git(&["add", "main.rs"], Some(&selected));
    assert_eq!(
        staged_files_in(repo.path(), None),
        vec!["NOTE.md".to_string()]
    );
    assert_eq!(
        staged_files_in(
            repo.path(),
            Some(("GIT_INDEX_FILE", selected.into_os_string()))
        ),
        vec!["main.rs".to_string()]
    );
}

#[test]
fn staged_files_lists_both_paths_of_a_staged_rename() {
    let repo = tempfile::tempdir().unwrap();
    let git = |args: &[&str]| git_in(repo.path(), args);
    git(&["init", "--quiet"]);
    std::fs::write(repo.path().join("people.csv"), "a,b\n1,2\n3,4\n5,6\n").unwrap();
    git(&["add", "people.csv"]);
    git(&["commit", "--quiet", "-m", "base"]);
    std::fs::create_dir(repo.path().join("docs")).unwrap();
    git(&["mv", "people.csv", "docs/people.csv"]);
    let mut staged = staged_files(repo.path());
    staged.sort();
    assert_eq!(
        staged,
        vec!["docs/people.csv".to_string(), "people.csv".to_string()]
    );
}

#[test]
fn staged_files_is_empty_with_nothing_staged() {
    let repo = tempfile::tempdir().unwrap();
    git_in(repo.path(), &["init", "--quiet"]);
    assert!(staged_files(repo.path()).is_empty());
}

#[test]
fn classify_docs_only_short_circuits_to_false_on_an_empty_staged_list() {
    let repo = tempfile::tempdir().unwrap();
    assert!(!classify_docs_only(repo.path(), &[]));
}
