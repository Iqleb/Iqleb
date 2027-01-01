use super::argument_parsing::defaults;
use super::git_fixture::{git_in as git, saved_summary};
use super::*;

fn branch_ahead_of_main() -> tempfile::TempDir {
    let repo = tempfile::tempdir().unwrap();
    git(repo.path(), &["init", "--quiet", "--initial-branch=work"]);
    std::fs::write(repo.path().join("tracked.txt"), "a\n").unwrap();
    git(repo.path(), &["add", "."]);
    git(repo.path(), &["commit", "--quiet", "-m", "base"]);
    git(
        repo.path(),
        &["update-ref", "refs/remotes/origin/main", "HEAD"],
    );
    std::fs::create_dir(repo.path().join("notes")).unwrap();
    std::fs::write(repo.path().join("notes/new.md"), "n\n").unwrap();
    git(repo.path(), &["add", "."]);
    git(repo.path(), &["commit", "--quiet", "-m", "branch"]);
    repo
}

fn fetch_moves_origin_main(repo: &Path) {
    git(repo, &["checkout", "--quiet", "--detach", "origin/main"]);
    std::fs::write(repo.join("tracked.txt"), "changed on main\n").unwrap();
    git(repo, &["commit", "--quiet", "-am", "main moved"]);
    git(repo, &["update-ref", "refs/remotes/origin/main", "HEAD"]);
    git(repo, &["checkout", "--quiet", "-"]);
}

#[test]
fn a_fetch_between_two_steps_leaves_both_on_the_run_start_base() {
    let repo = branch_ahead_of_main();
    let start = git(repo.path(), &["rev-parse", "origin/main"]);
    let base = pinned_base(repo.path()).unwrap();

    let first = changed_since_main(repo.path(), &base).unwrap();
    fetch_moves_origin_main(repo.path());
    let second = changed_since_main(repo.path(), &base).unwrap();

    assert_ne!(git(repo.path(), &["rev-parse", "origin/main"]), start);
    assert_eq!(base, start);
    assert_eq!(first, ["notes/new.md"]);
    assert_eq!(second, first);
    for args in [CONFLICT_MARKERS_FULL_ARGS, TEST_HYGIENE_FULL_ARGS] {
        let args = with_base(args, &base);
        assert_eq!(args[args.len() - 2..], ["--base", start.as_str()]);
    }
}

#[test]
fn the_pinned_base_falls_back_to_main_and_names_both_refs_when_neither_resolves() {
    let repo = tempfile::tempdir().unwrap();
    git(repo.path(), &["init", "--quiet", "--initial-branch=main"]);

    assert_eq!(
        pinned_base(repo.path()).unwrap_err(),
        "neither origin/main nor main resolves locally"
    );

    std::fs::write(repo.path().join("tracked.txt"), "a\n").unwrap();
    git(repo.path(), &["add", "."]);
    git(repo.path(), &["commit", "--quiet", "-m", "base"]);
    let main = git(repo.path(), &["rev-parse", "main"]);

    assert_eq!(pinned_base(repo.path()).unwrap(), main);
}

#[test]
fn the_merged_comment_only_shortcut_gets_the_pinned_base() {
    let repo = branch_ahead_of_main();
    let base = pinned_base(repo.path()).unwrap();
    with_stub_scripts(repo.path(), &base);

    let merged = merged_options();
    assert!(try_comment_only(repo.path(), &merged, &base));
    assert!(!try_comment_only(repo.path(), &merged, "origin/main"));
    assert!(!try_comment_only(repo.path(), &defaults(), &base));
}

fn with_stub_scripts(repo: &Path, base: &str) {
    let scripts = repo.join("scripts/ci");
    std::fs::create_dir_all(&scripts).unwrap();
    std::fs::write(
        scripts.join("comment-only.mjs"),
        format!(
            "process.exit(process.argv.slice(2).join(\" \") === \"--base {base} --merged\" ? 0 : 1);\n"
        ),
    )
    .unwrap();
    std::fs::write(scripts.join("staged-guard.mjs"), "process.exit(0);\n").unwrap();
    git(repo, &["add", "."]);
    git(repo, &["commit", "--quiet", "-m", "stubs"]);
}

fn merged_options() -> Options {
    Options {
        merged: true,
        ..defaults()
    }
}

#[test]
fn the_run_start_ends_the_run_when_the_comment_only_shortcut_passes_on_the_pinned_base() {
    let repo = branch_ahead_of_main();
    let base = pinned_base(repo.path()).unwrap();
    with_stub_scripts(repo.path(), &base);

    assert_eq!(start(repo.path(), &merged_options()), Ok(None));
}

#[test]
fn the_run_start_refuses_a_merged_run_whose_head_lacks_the_pinned_base() {
    let repo = branch_ahead_of_main();
    let base = pinned_base(repo.path()).unwrap();
    with_stub_scripts(repo.path(), &base);
    fetch_moves_origin_main(repo.path());

    let err = start(repo.path(), &merged_options()).unwrap_err();
    assert!(err.contains("origin/main is not merged into HEAD"), "{err}");
}

fn with_logging_stub_scripts(repo: &Path, log: &Path) {
    let scripts = repo.join("scripts/ci");
    std::fs::create_dir_all(&scripts).unwrap();
    std::fs::write(scripts.join("comment-only.mjs"), "process.exit(1);\n").unwrap();
    for name in ["staged-guard", "conflict-markers", "test-hygiene"] {
        std::fs::write(
            scripts.join(format!("{name}.mjs")),
            format!(
                "import {{ appendFileSync }} from \"node:fs\";\nappendFileSync({log:?}, \"{name} \" + process.argv.slice(2).join(\" \") + \"\\n\");\n"
            ),
        )
        .unwrap();
    }
    git(repo, &["add", "."]);
    git(repo, &["commit", "--quiet", "-m", "stubs"]);
}

#[test]
fn a_fetch_mid_run_leaves_every_later_preflight_step_on_the_run_start_base() {
    let repo = branch_ahead_of_main();
    let logs = tempfile::tempdir().unwrap();
    let log = logs.path().join("steps.log");
    with_logging_stub_scripts(repo.path(), &log);
    let run_start = git(repo.path(), &["rev-parse", "origin/main"]);
    let options = merged_options();

    let base = start(repo.path(), &options).unwrap().unwrap();
    fetch_moves_origin_main(repo.path());
    let (diff, changed) = changed_lists(repo.path(), &base);
    let mut results = Vec::new();
    run_base_steps(repo.path(), &options, &base, &mut results);
    let head = git(repo.path(), &["rev-parse", "HEAD"]);
    finish(Profile::Full, repo.path(), &head, &base, &results).unwrap();

    assert_ne!(git(repo.path(), &["rev-parse", "origin/main"]), run_start);
    assert_eq!(base.as_deref(), Ok(run_start.as_str()));
    let branch_paths = [
        "notes/new.md",
        "scripts/ci/comment-only.mjs",
        "scripts/ci/conflict-markers.mjs",
        "scripts/ci/staged-guard.mjs",
        "scripts/ci/test-hygiene.mjs",
    ];
    assert_eq!(diff.unwrap(), branch_paths);
    assert_eq!(changed.unwrap(), branch_paths);
    assert_eq!(
        std::fs::read_to_string(&log).unwrap(),
        format!(
            "staged-guard --base {run_start}\nconflict-markers --base {run_start}\ntest-hygiene --base {run_start}\n"
        )
    );
    assert!(saved_summary(repo.path()).contains(&format!("\nBASE {run_start}\n")));
}

fn options_with_base(base: &str) -> Options {
    Options {
        base: Some(base.to_string()),
        ..merged_options()
    }
}

#[test]
fn a_given_base_starts_the_run_after_origin_main_moved() {
    let repo = branch_ahead_of_main();
    let logs = tempfile::tempdir().unwrap();
    let log = logs.path().join("steps.log");
    with_logging_stub_scripts(repo.path(), &log);
    let merged = git(repo.path(), &["rev-parse", "origin/main"]);
    let options = options_with_base(&merged);

    assert_eq!(
        start(repo.path(), &options),
        Ok(Some(Ok(merged.clone()))),
        "the current origin/main is accepted"
    );
    fetch_moves_origin_main(repo.path());

    assert_ne!(git(repo.path(), &["rev-parse", "origin/main"]), merged);
    assert_eq!(start(repo.path(), &options), Ok(Some(Ok(merged.clone()))));
    assert_eq!(
        std::fs::read_to_string(&log).unwrap(),
        format!("staged-guard --base {merged}\n").repeat(2)
    );
}

#[test]
fn a_given_base_that_is_not_the_merged_origin_main_commit_is_refused() {
    let repo = branch_ahead_of_main();
    let base = git(repo.path(), &["rev-parse", "origin/main"]);
    with_stub_scripts(repo.path(), &base);
    let refused = |commit: &str| {
        let error = start(repo.path(), &options_with_base(commit)).unwrap_err();
        assert!(
            error.contains(&format!(
                "--base {commit} is not the newest origin/main commit in HEAD"
            )),
            "{error}"
        );
    };

    refused(&git(repo.path(), &["rev-parse", "HEAD"]));
    refused("no-such-commit");
    fetch_moves_origin_main(repo.path());
    refused(&git(repo.path(), &["rev-parse", "origin/main"]));
    git(
        repo.path(),
        &["merge", "--quiet", "--no-edit", "origin/main"],
    );
    refused(&base);
}

#[test]
fn the_pinned_base_prefers_origin_main_over_a_local_main_that_lags_it() {
    let repo = branch_ahead_of_main();
    git(repo.path(), &["branch", "--force", "main", "origin/main"]);
    fetch_moves_origin_main(repo.path());

    assert_ne!(
        git(repo.path(), &["rev-parse", "main"]),
        git(repo.path(), &["rev-parse", "origin/main"])
    );
    assert_eq!(
        pinned_base(repo.path()).unwrap(),
        git(repo.path(), &["rev-parse", "origin/main"])
    );
}
