use super::support::*;
use super::*;

fn alloc_steps() -> Vec<Step> {
    vec![step(ALLOC_LINT_STEP, Vec::new()), step("fmt", Vec::new())]
}

fn ran(repo: &Repo, path: &str) -> Vec<String> {
    repo.branch_from_main("pr");
    commit_file(repo.path(), path, "x");
    let seen = std::cell::RefCell::new(Vec::new());
    let runner = |dir: &Path, step: &Step| {
        seen.borrow_mut().push(step.name.to_string());
        file_runner(dir, step)
    };
    check(repo.path(), "main", "HEAD", &alloc_steps(), &runner).unwrap();
    seen.into_inner()
}

#[test]
fn the_rewrite_step_runs_first_when_the_diff_touches_a_scanned_tree() {
    for path in ["core/src/a.rs", "iqleb-image/src/b.rs"] {
        let repo = Repo::new();
        repo.publish_main();
        assert_eq!(ran(&repo, path), [ALLOC_LINT_STEP, "fmt"], "{path}");
    }
}

#[test]
fn the_rewrite_step_is_skipped_for_any_other_diff() {
    for path in ["other/a.md", "core/srcs/a.rs", "core/tests/a.rs"] {
        let repo = Repo::new();
        repo.publish_main();
        assert_eq!(ran(&repo, path), ["fmt"], "{path}");
    }
}

#[test]
fn a_failing_rewrite_step_is_introduced_by_the_branch() {
    let repo = Repo::new();
    repo.publish_main();
    repo.branch_from_main("pr");
    commit_file(repo.path(), "core/src/a.rs", "x");
    commit_file(
        repo.path(),
        "alloc-lint.txt",
        "error: alloc-lint rewrote 1 moved entries in the allowlist; commit the rewrite\n",
    );
    let found = findings(check(repo.path(), "main", "HEAD", &alloc_steps(), &file_runner).unwrap());
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].step, ALLOC_LINT_STEP);
    assert_eq!(found[0].verdict, Verdict::Introduced);
}
