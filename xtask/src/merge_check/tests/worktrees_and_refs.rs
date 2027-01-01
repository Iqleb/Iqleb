use super::support::*;
use super::*;

#[test]
fn conflicting_branch_reports_paths_and_leaves_no_trace() {
    let repo = diverged(("seed", "branch side"), ("seed", "main side"));
    let head = git_in(repo.path(), &["rev-parse", "HEAD"]);

    match run_check(&repo, "HEAD") {
        Checked::Conflict(paths) => assert_eq!(paths, ["seed"]),
        Checked::Done { .. } => panic!("expected a conflict"),
    }
    assert_untouched(&repo, "pr", &head);
}

#[test]
fn stale_worktree_of_a_dead_run_is_removed_and_a_live_runs_worktree_is_kept() {
    let repo = Repo::new();
    repo.publish_main();
    let head = git_in(repo.path(), &["rev-parse", "HEAD"]);
    let dead = repo.path().join(".git/merge-check-4294967295-0");
    let live = repo
        .path()
        .join(format!(".git/merge-check-{}-999999", std::process::id()));
    for dir in [&dead, &live] {
        git_in(
            repo.path(),
            &["worktree", "add", "-q", "--detach", &dir.to_string_lossy()],
        );
    }

    assert!(findings(run_check(&repo, "HEAD")).is_empty());

    assert!(!dead.exists());
    assert!(live.exists());
    git_in(
        repo.path(),
        &["worktree", "remove", "--force", &live.to_string_lossy()],
    );
    assert_untouched(&repo, "main", &head);
}

#[test]
fn a_run_started_inside_another_run_does_not_delete_its_worktree() {
    let repo = Repo::new();
    repo.publish_main();
    let runner = |dir: &Path, step: &Step| {
        let inner = check(repo.path(), "main", "HEAD", &[], &file_runner).unwrap();
        assert!(matches!(inner, Checked::Done { .. }));
        assert!(dir.exists());
        file_runner(dir, step)
    };

    let checked = check(repo.path(), "main", "HEAD", &lint_steps(), &runner).unwrap();

    assert!(findings(checked).is_empty());
}

#[test]
fn base_is_origin_main_even_when_the_local_branch_has_diverged() {
    let repo = Repo::new();
    repo.publish_main();
    repo.branch_from_main("pr");
    commit_file(repo.path(), "feature", "x");
    repo.checkout("main");
    commit_file(repo.path(), "local-only", "x");
    repo.checkout("pr");
    let origin_main = git_in(repo.path(), &["rev-parse", "origin/main"]);
    let seen = std::cell::RefCell::new(Vec::new());
    let runner = |dir: &Path, step: &Step| {
        seen.borrow_mut().push(dir.join("local-only").exists());
        file_runner(dir, step)
    };

    let checked = check(repo.path(), "main", "pr", &lint_steps(), &runner).unwrap();

    let Checked::Done { base_sha, .. } = checked else {
        panic!("unexpected conflict");
    };
    assert_eq!(base_sha, origin_main);
    assert!(seen.borrow().iter().all(|local| !*local));
}

#[test]
fn head_already_contained_in_the_base_gives_inherited_verdicts_instead_of_an_error() {
    let repo = Repo::new();
    repo.branch_from_main("pr");
    repo.checkout("main");
    commit_file(
        repo.path(),
        "clippy.txt",
        &diag("useless format", "a.rs", 3),
    );
    repo.publish_main();
    repo.checkout("pr");
    let head = git_in(repo.path(), &["rev-parse", "HEAD"]);

    let found = findings(run_check(&repo, "HEAD"));

    assert_eq!(found.len(), 1);
    assert_eq!(found[0].verdict, Verdict::Inherited);
    assert_untouched(&repo, "pr", &head);
}

#[test]
fn nonexistent_base_is_an_error_and_leaves_no_trace() {
    let repo = Repo::new();
    repo.publish_main();
    let head = git_in(repo.path(), &["rev-parse", "HEAD"]);

    assert!(check(repo.path(), "nope", "HEAD", &lint_steps(), &file_runner).is_err());
    assert_untouched(&repo, "main", &head);
}

#[test]
fn refs_that_could_be_read_as_git_options_or_ranges_are_rejected() {
    for bad in ["-x", "--upload-pack=evil", "..", "a..b", ""] {
        assert!(valid_ref(bad).is_err(), "{bad:?}");
        assert!(
            parse_args(&["--base".to_string(), bad.to_string()]).is_err(),
            "{bad:?}"
        );
    }
    assert!(parse_args(&["a..b".to_string()]).is_err());
    assert_eq!(valid_ref("release/1.x").unwrap(), "release/1.x");
}

#[test]
fn relative_target_dir_is_resolved_against_the_callers_directory() {
    let repo = Path::new("/repo");
    let relative = target_dir(repo, Some("tgt".into())).unwrap();

    assert_eq!(relative, std::env::current_dir().unwrap().join("tgt"));
    assert_eq!(target_dir(repo, None).unwrap(), repo.join("target"));
    let absolute = std::env::temp_dir().join("abs-tgt");
    assert_eq!(
        target_dir(repo, Some(absolute.clone().into())).unwrap(),
        absolute
    );
}

#[test]
fn unknown_ref_is_an_error_not_a_verdict() {
    let repo = Repo::new();
    repo.publish_main();

    assert!(check(
        repo.path(),
        "main",
        "no-such-ref",
        &lint_steps(),
        &file_runner
    )
    .is_err());
}
