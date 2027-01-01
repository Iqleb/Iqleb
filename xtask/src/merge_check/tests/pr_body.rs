use std::cell::RefCell;

use super::support::*;
use super::*;

type Calls = RefCell<Vec<(Vec<String>, String)>>;

fn stub<'a>(
    calls: &'a Calls,
    ok: bool,
    output: &'a str,
) -> impl Fn(&[String], &str) -> Outcome + 'a {
    move |args, stdin| {
        calls.borrow_mut().push((args.to_vec(), stdin.to_string()));
        Outcome {
            ok,
            output: output.to_string(),
        }
    }
}

fn workspace_root() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .to_path_buf()
}

fn real_runner(args: &[String], stdin: &str) -> Outcome {
    node_body_check(&workspace_root(), args, stdin)
}

fn pr_with_files(repo: &Repo, paths: &[&str]) -> (String, String) {
    repo.branch_from_main("pr");
    for path in paths {
        commit_file(repo.path(), path, "x");
    }
    let head = git_in(repo.path(), &["rev-parse", "HEAD"]);
    repo.checkout("main");
    repo.publish_main();
    (head, git_in(repo.path(), &["rev-parse", "origin/main"]))
}

fn docs_pr(repo: &Repo) -> (String, String) {
    pr_with_files(repo, &["pr-note.txt"])
}

fn checked(
    repo: &Repo,
    head: &str,
    base: &str,
    code: u8,
    runner: &dyn Fn(&[String], &str) -> Outcome,
) -> (Vec<String>, u8) {
    body_report(repo.path(), "b.md", head, base, code, runner).unwrap()
}

fn answered(
    (repo, head, base): (&Repo, &str, &str),
    code: u8,
    ok: bool,
    output: &str,
) -> (Vec<String>, u8) {
    checked(repo, head, base, code, &stub(&Calls::default(), ok, output))
}

fn body_text(head: &str, evidence_head: &str, base: &str) -> String {
    let tree = git_in(Path::new("."), &["rev-parse", "HEAD^{tree}"]);
    format!(
        "## Evidence\n\n- Base: {base}\n- Head: {evidence_head}\n- Tree: {tree}\n\n```text\n=== preflight summary\nHEAD  {head}\nPASS  fmt  (1s)\n```\n\n## Not exercised\n\nWindows.\n"
    )
}

fn write_body(text: &str) -> (tempfile::TempDir, String) {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("body.md");
    std::fs::write(&file, text).unwrap();
    let path = file.to_string_lossy().into_owned();
    (dir, path)
}

#[test]
fn single_mode_takes_one_pr_body_file() {
    let (head, base, tests, body) = parse_args(&owned(&["pr", "--pr-body", "body.md"])).unwrap();

    assert_eq!((head.as_str(), base.as_str(), tests), ("pr", "main", false));
    assert_eq!(body.as_deref(), Some("body.md"));
    assert_eq!(parse_args(&owned(&["pr"])).unwrap().3, None);
    assert!(parse_args(&owned(&["--pr-body"])).is_err());
    assert!(parse_args(&owned(&["--pr-body", "--tests"])).is_err());
}

#[test]
fn batch_mode_needs_one_pr_body_per_head_or_none() {
    let batch = |args: &[&str]| parse_batch(&owned(args));

    assert!(batch(&["--batch", "a", "b"]).unwrap().pr_bodies.is_empty());
    assert_eq!(
        batch(&[
            "--batch",
            "a",
            "--pr-body",
            "x.md",
            "b",
            "--pr-body",
            "y.md"
        ])
        .unwrap()
        .pr_bodies,
        ["x.md", "y.md"]
    );
    assert!(batch(&["--batch", "a", "b", "--pr-body", "x.md"]).is_err());
    assert!(batch(&["--batch", "a", "--pr-body"]).is_err());
}

#[test]
fn expect_tree_refuses_pr_body() {
    assert!(parse_command(&owned(&["--expect-tree", "abcdef0", "--pr-body", "b.md"])).is_err());
}

#[test]
fn runner_gets_head_base_files_and_stdin() {
    let repo = Repo::new();
    let (head, base) = docs_pr(&repo);
    let calls = Calls::default();

    checked(&repo, &head, &base, 0, &stub(&calls, true, ""));

    let calls = calls.borrow();
    assert_eq!(calls.len(), 1);
    let args = &calls[0].0;
    assert_eq!(
        args[..9],
        owned(&[
            "scripts/ci/pr-body-check.mjs",
            "--body",
            "b.md",
            "--head",
            &head,
            "--base",
            &base,
            "--files",
            "-"
        ])
    );
    assert_eq!(args[9], "--root");
    assert_eq!(args.len(), 11);
    assert!(args[10].contains(WORKTREE_PREFIX), "{}", args[10]);
    assert_eq!(calls[0].1, "pr-note.txt\n");
}

#[test]
fn no_pr_body_means_no_run_no_lines_and_the_same_code() {
    let repo = Repo::new();
    docs_pr(&repo);
    let calls = Calls::default();

    for code in [0, 1, 2, 3] {
        let report = single_body(
            repo.path(),
            "pr",
            "main",
            None,
            code,
            &stub(&calls, false, "x"),
        )
        .unwrap();
        assert_eq!(report, (Vec::new(), code));
    }
    assert!(calls.borrow().is_empty());
}

#[test]
fn a_conflict_skips_the_body_check() {
    let repo = Repo::new();
    docs_pr(&repo);
    let calls = Calls::default();

    let report = single_body(
        repo.path(),
        "pr",
        "main",
        Some("b.md"),
        EXIT_CONFLICT,
        &stub(&calls, false, "x"),
    )
    .unwrap();

    assert_eq!(report, (Vec::new(), EXIT_CONFLICT));
    assert!(calls.borrow().is_empty());
}

#[test]
fn single_mode_checks_the_resolved_head_against_origin_main() {
    let repo = Repo::new();
    let (head, base) = docs_pr(&repo);
    let calls = Calls::default();

    let (lines, code) = single_body(
        repo.path(),
        "pr",
        "main",
        Some("b.md"),
        0,
        &stub(&calls, false, "bad\n"),
    )
    .unwrap();

    let calls = calls.borrow();
    assert_eq!(
        (calls[0].0[4].as_str(), calls[0].0[6].as_str()),
        (head.as_str(), base.as_str())
    );
    assert_eq!(code, EXIT_INTRODUCED);
    assert_eq!(lines.last().unwrap(), "NOT MERGEABLE: PR body");
}

#[test]
fn a_missing_program_is_a_failed_outcome() {
    let outcome = run_program("iqleb-no-such-program", Path::new("."), &[], "");

    assert!(!outcome.ok);
    assert!(outcome
        .output
        .starts_with("failed to run iqleb-no-such-program"));
}

#[test]
fn a_failing_script_is_listed_and_makes_the_merge_not_mergeable() {
    let repo = Repo::new();
    let (head, base) = docs_pr(&repo);
    let output = "Evidence Head 7daa2097 is not the PR head\nno Head: line\n";

    let (lines, code) = answered((&repo, &head, &base), 0, false, output);

    assert_eq!(code, EXIT_INTRODUCED);
    assert_eq!(
        lines,
        [
            "PR BODY",
            "  Evidence Head 7daa2097 is not the PR head",
            "  no Head: line",
            "NOT MERGEABLE: PR body"
        ]
    );
}

#[test]
fn a_failing_script_with_no_output_is_still_a_defect() {
    let repo = Repo::new();
    let (head, base) = docs_pr(&repo);

    let (lines, code) = answered((&repo, &head, &base), 0, false, "");

    assert_eq!(code, EXIT_INTRODUCED);
    assert!(lines.contains(&"NOT MERGEABLE: PR body".to_string()));
}

#[test]
fn a_passing_script_keeps_the_code_and_prints_ok() {
    let repo = Repo::new();
    let (head, base) = docs_pr(&repo);

    for code in [0, 1, 3] {
        let (lines, next) = answered((&repo, &head, &base), code, true, "pr-body-check: ok\n");
        assert_eq!(
            (lines, next),
            (owned(&["PR BODY", "pr-body-check: ok"]), code)
        );
    }
}

#[test]
fn a_defect_keeps_a_nonzero_code_from_the_tree_checks() {
    let repo = Repo::new();
    let (head, base) = docs_pr(&repo);

    for code in [1, 2, 3] {
        let (_, next) = answered((&repo, &head, &base), code, false, "bad\n");
        assert_eq!(next, code);
    }
}

#[test]
fn a_line_containing_rebase_needed_is_still_a_defect() {
    let repo = Repo::new();
    let (head, base) = docs_pr(&repo);

    let output = "Where else names 'x/y.rs' which is not in the tree: rebase-needed\n";
    let (lines, code) = answered((&repo, &head, &base), 0, false, output);

    assert_eq!(code, EXIT_INTRODUCED);
    assert_eq!(lines.last().unwrap(), "NOT MERGEABLE: PR body");
}

fn moved_main(repo: &Repo, path: &str) -> (String, String, String) {
    repo.publish_main();
    let evidence = git_in(repo.path(), &["rev-parse", "main"]);
    repo.branch_from_main("pr");
    commit_file(repo.path(), "pr-note.txt", "pr");
    let head = git_in(repo.path(), &["rev-parse", "HEAD"]);
    repo.checkout("main");
    commit_file(repo.path(), path, "moved");
    repo.publish_main();
    let base = git_in(repo.path(), &["rev-parse", "origin/main"]);
    (evidence, head, base)
}

#[test]
fn a_base_mismatch_is_ignored_when_main_moved_in_other_paths() {
    let repo = Repo::new();
    let (evidence, head, base) = moved_main(&repo, "other.txt");
    let output = format!("Evidence Base {evidence} is not {base}\n");

    let (lines, code) = answered((&repo, &head, &base), 0, false, &output);

    assert_eq!(
        (lines.last().unwrap().as_str(), code),
        ("pr-body-check: ok", 0)
    );
}

#[test]
fn a_base_mismatch_blocks_when_main_moved_in_a_pr_path() {
    let repo = Repo::new();
    let (evidence, head, base) = moved_main(&repo, "pr-note.txt");
    let output = format!("Evidence Base {evidence} is not {base}\n");

    let (lines, code) = answered((&repo, &head, &base), 0, false, &output);

    assert_eq!(code, EXIT_INTRODUCED);
    assert_eq!(
        lines[1],
        format!("  Evidence Base {evidence} is not {base}")
    );
}

#[test]
fn a_base_mismatch_blocks_when_the_evidence_base_is_not_an_ancestor() {
    let repo = Repo::new();
    let (_, head, base) = moved_main(&repo, "other.txt");
    let stranger = "0123456789abcdef0123456789abcdef01234567";
    let output = format!("Evidence Base {stranger} is not {base}\n");

    let (_, code) = answered((&repo, &head, &base), 0, false, &output);

    assert_eq!(code, EXIT_INTRODUCED);
}

const REVIEW_LINE: &str = "REVIEW Where else: issue #5143 is in no git log subject or body, docs/changes name or other committed doc; look it up";

#[test]
fn a_review_line_beside_a_tolerated_base_mismatch_is_a_hint_and_does_not_block() {
    let repo = Repo::new();
    let (evidence, head, base) = moved_main(&repo, "other.txt");
    let output = format!("{REVIEW_LINE}\nEvidence Base {evidence} is not {base}\n");

    let (lines, code) = answered((&repo, &head, &base), 0, false, &output);

    assert_eq!(code, 0);
    assert_eq!(
        lines,
        [
            "PR BODY".to_string(),
            format!("  {REVIEW_LINE}"),
            "pr-body-check: ok".to_string()
        ]
    );
}

#[test]
fn a_real_defect_beside_a_tolerated_base_mismatch_still_blocks() {
    let repo = Repo::new();
    let (evidence, head, base) = moved_main(&repo, "other.txt");
    let output = format!(
        "{REVIEW_LINE}\nEvidence Base {evidence} is not {base}\nno Head: line in the Evidence block\n"
    );

    let (lines, code) = answered((&repo, &head, &base), 0, false, &output);

    assert_eq!(code, EXIT_INTRODUCED);
    assert_eq!(
        lines,
        [
            "PR BODY".to_string(),
            format!("  {REVIEW_LINE}"),
            "  no Head: line in the Evidence block".to_string(),
            "NOT MERGEABLE: PR body".to_string()
        ]
    );
}

#[test]
fn a_failing_script_with_only_review_lines_still_blocks() {
    let repo = Repo::new();
    let (head, base) = docs_pr(&repo);
    let output = format!("{REVIEW_LINE}\n");

    let (lines, code) = answered((&repo, &head, &base), 0, false, &output);

    assert_eq!(code, EXIT_INTRODUCED);
    assert_eq!(
        lines,
        [
            "PR BODY".to_string(),
            format!("  {REVIEW_LINE}"),
            "  pr-body-check failed without a defect line".to_string(),
            "NOT MERGEABLE: PR body".to_string()
        ]
    );
}

#[test]
fn a_passing_script_prints_its_review_lines_as_hints() {
    let repo = Repo::new();
    let (head, base) = docs_pr(&repo);
    let output = format!("pr-body-check: ok\n{REVIEW_LINE}\n");

    for code in [0, 1] {
        let (lines, next) = answered((&repo, &head, &base), code, true, &output);
        assert_eq!(next, code);
        assert_eq!(
            lines,
            [
                "PR BODY".to_string(),
                format!("  {REVIEW_LINE}"),
                "pr-body-check: ok".to_string()
            ]
        );
    }
}

#[test]
fn a_stale_evidence_head_is_refused_and_the_corrected_one_passes() {
    let repo = Repo::new();
    let (head, base) = docs_pr(&repo);

    let (_dir, stale) = write_body(&body_text(&head, "7daa2097", &base));
    let (lines, code) = body_report(repo.path(), &stale, &head, &base, 0, &real_runner).unwrap();
    assert_eq!(code, EXIT_INTRODUCED);
    assert!(
        lines
            .iter()
            .any(|line| line.contains("Evidence Head 7daa2097 is not the PR head")),
        "{lines:?}"
    );

    let (_dir, fixed) = write_body(&body_text(&head, &head, &base));
    let (lines, code) = body_report(repo.path(), &fixed, &head, &base, 0, &real_runner).unwrap();
    assert_eq!(lines, ["PR BODY", "pr-body-check: ok"], "{lines:?}");
    assert_eq!(code, 0);
}

fn checked_batch(
    repo: &Repo,
    bodies: &[&str],
    runner: &dyn Fn(&[String], &str) -> Outcome,
) -> (Vec<String>, u8) {
    batch_report(
        repo.path(),
        &BatchArgs {
            pr_bodies: owned(bodies),
            ..batch_args(&["a", "b"])
        },
        &lint_steps(),
        None,
        &file_runner,
        runner,
    )
    .unwrap()
}

fn two_heads(repo: &Repo) -> (String, String) {
    let shas = (
        branch(repo, "a", "a.txt", "a"),
        branch(repo, "b", "b.txt", "b"),
    );
    repo.publish_main();
    shas
}

#[test]
fn batch_checks_every_body_against_its_own_head() {
    let repo = Repo::new();
    let (a, b) = two_heads(&repo);
    let calls = Calls::default();

    let (lines, code) = checked_batch(&repo, &["a.md", "b.md"], &stub(&calls, true, ""));

    let calls = calls.borrow();
    let seen: Vec<(&str, &str)> = calls
        .iter()
        .map(|(args, _)| (args[2].as_str(), args[4].as_str()))
        .collect();
    assert_eq!(seen, [("a.md", a.as_str()), ("b.md", b.as_str())]);
    assert_eq!(code, 0);
    assert_eq!(lines.iter().filter(|line| *line == "PR BODY").count(), 2);
}

#[test]
fn batch_fails_when_one_body_has_a_defect() {
    let repo = Repo::new();
    let (_, b) = two_heads(&repo);
    let runner = |args: &[String], _: &str| Outcome {
        ok: args[4] != b,
        output: "Evidence Head x is not the PR head\n".to_string(),
    };

    let (lines, code) = checked_batch(&repo, &["a.md", "b.md"], &runner);

    assert_eq!(code, EXIT_INTRODUCED);
    assert_eq!(
        lines
            .iter()
            .filter(|l| *l == "NOT MERGEABLE: PR body")
            .count(),
        1
    );
    assert!(lines.contains(&format!("head {b}")));
}

#[test]
fn batch_skips_the_body_of_a_head_already_in_main() {
    let repo = Repo::new();
    let (a, b) = two_heads(&repo);
    git_in(repo.path(), &["merge", "-q", "--no-ff", "-m", "land", "a"]);
    repo.publish_main();
    let calls = Calls::default();

    checked_batch(&repo, &["a.md", "b.md"], &stub(&calls, true, ""));

    let calls = calls.borrow();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].0[4], b);
    assert_ne!(calls[0].0[4], a);
}

#[test]
fn batch_without_bodies_prints_no_body_lines() {
    let repo = Repo::new();
    two_heads(&repo);

    let (lines, code) = checked_batch(&repo, &[], &no_body);

    assert_eq!(code, 0);
    assert!(lines
        .iter()
        .all(|line| !line.contains("PR BODY") && !line.starts_with("head ")));
}

#[test]
fn a_base_mismatch_blocks_when_the_evidence_base_is_a_commit_the_head_lacks() {
    let repo = Repo::new();
    let (_, head, base) = moved_main(&repo, "moved.txt");
    repo.branch_from_main("sibling");
    commit_file(repo.path(), "sibling.txt", "sibling");
    let evidence = git_in(repo.path(), &["rev-parse", "HEAD"]);
    repo.checkout("main");
    let output = format!("Evidence Base {evidence} is not {base}\n");

    let (_, code) = answered((&repo, &head, &base), 0, false, &output);

    assert_eq!(code, EXIT_INTRODUCED);
}

#[test]
fn a_non_ascii_path_reaches_the_script_unquoted() {
    let repo = Repo::new();
    let (head, base) = pr_with_files(&repo, &["core/src/read/é.rs"]);
    let calls = Calls::default();

    checked(&repo, &head, &base, 0, &stub(&calls, true, ""));

    assert_eq!(calls.borrow()[0].1, "core/src/read/é.rs\n");
}

#[test]
fn a_path_with_a_newline_is_refused_by_name() {
    let repo = Repo::new();
    repo.branch_from_main("pr");
    commit_path_without_file(repo.path(), "a\nb.txt", "x");
    let head = git_in(repo.path(), &["rev-parse", "HEAD"]);
    git_in(repo.path(), &["checkout", "-q", "-f", "main"]);
    repo.publish_main();
    let base = git_in(repo.path(), &["rev-parse", "origin/main"]);
    let calls = Calls::default();

    let error = body_report(
        repo.path(),
        "b.md",
        &head,
        &base,
        0,
        &stub(&calls, true, ""),
    )
    .unwrap_err();

    assert!(
        error.contains("a\\nb.txt") && error.contains("newline"),
        "{error}"
    );
    assert!(calls.borrow().is_empty());
}

#[test]
fn a_body_file_that_is_missing_a_directory_empty_or_not_utf8_is_refused_by_name() {
    let dir = tempfile::tempdir().unwrap();
    let empty = dir.path().join("empty.md");
    let binary = dir.path().join("binary.md");
    std::fs::write(&empty, "").unwrap();
    std::fs::write(&binary, [0xff, 0xfe, 0x41]).unwrap();
    let missing = dir.path().join("missing.md");

    for (file, reason) in [
        (&missing, "cannot read it"),
        (&dir.path().to_path_buf(), "cannot read it"),
        (&empty, "the file is empty"),
        (&binary, "not valid UTF-8"),
    ] {
        let name = file.to_string_lossy();
        let error = body_path(&name).unwrap_err();
        assert!(error.starts_with(&format!("--pr-body {name}: ")), "{error}");
        assert!(error.contains(reason), "{error}");
        assert_eq!(error.lines().count(), 1, "{error}");
    }
}

#[test]
fn a_relative_body_path_becomes_absolute_against_the_callers_directory() {
    let path = body_path("Cargo.toml").unwrap();

    assert!(Path::new(&path).is_absolute());
    assert!(Path::new(&path).is_file());
}

#[test]
fn bodies_are_made_absolute_for_single_and_batch_and_other_modes_pass_through() {
    let single = absolute_bodies(Invocation::Single {
        head: "pr".to_string(),
        base: "main".to_string(),
        tests: false,
        pr_body: Some("Cargo.toml".to_string()),
    })
    .unwrap();
    let Invocation::Single { pr_body, .. } = single else {
        panic!("not single");
    };
    assert!(Path::new(&pr_body.unwrap()).is_absolute());

    let mut args = batch_args(&["a"]);
    args.pr_bodies = owned(&["Cargo.toml"]);
    let Invocation::Batch(batch) = absolute_bodies(Invocation::Batch(args)).unwrap() else {
        panic!("not batch");
    };
    assert!(Path::new(&batch.pr_bodies[0]).is_absolute());

    assert!(absolute_bodies(Invocation::Single {
        head: "pr".to_string(),
        base: "main".to_string(),
        tests: false,
        pr_body: Some("no-such-file.md".to_string()),
    })
    .is_err());
    let expect = Invocation::ExpectTree {
        tree: "abcdef0".to_string(),
        base: "main".to_string(),
    };
    assert_eq!(
        absolute_bodies(expect).unwrap(),
        Invocation::ExpectTree {
            tree: "abcdef0".to_string(),
            base: "main".to_string(),
        }
    );
}

#[test]
fn a_local_branch_named_like_the_base_is_not_used_as_the_base() {
    let repo = Repo::new();
    let (head, base) = docs_pr(&repo);
    commit_file(repo.path(), "local-only.txt", "local");
    let calls = Calls::default();

    single_body(
        repo.path(),
        "pr",
        "main",
        Some("b.md"),
        0,
        &stub(&calls, true, ""),
    )
    .unwrap();

    assert_ne!(git_in(repo.path(), &["rev-parse", "main"]), base);
    assert_eq!(calls.borrow()[0].0[4], head);
    assert_eq!(calls.borrow()[0].0[6], base);
}

fn where_else_body(head: &str, base: &str, claim: &str) -> String {
    format!(
        "{}\n## Where else\n\nSearched {claim}.\n",
        body_text(head, head, base)
    )
}

#[test]
fn the_root_is_a_checkout_of_the_head_so_a_file_the_pr_adds_is_found() {
    let repo = Repo::new();
    let added = format!("{}/{}", "docs", "added-by-the-pr.md");
    let (head, base) = pr_with_files(&repo, &[&added]);
    let (_dir, file) = write_body(&where_else_body(&head, &base, &format!("`{added}`")));

    let (lines, code) = body_report(repo.path(), &file, &head, &base, 0, &real_runner).unwrap();

    assert_eq!((lines.len(), code), (2, 0), "{lines:?}");
}

#[test]
fn a_where_else_path_missing_at_the_head_is_a_defect() {
    let repo = Repo::new();
    let (head, base) = docs_pr(&repo);
    let missing = format!("{}/{}", "docs", "not-in-the-tree.md");
    let (_dir, file) = write_body(&where_else_body(&head, &base, &format!("`{missing}`")));

    let (lines, code) = body_report(repo.path(), &file, &head, &base, 0, &real_runner).unwrap();

    assert_eq!(code, EXIT_INTRODUCED);
    assert!(
        lines.iter().any(|line| line.contains(&missing)),
        "{lines:?}"
    );
    assert_eq!(lines.last().unwrap(), "NOT MERGEABLE: PR body");
}

#[test]
fn the_head_checkout_is_removed_after_the_check() {
    let repo = Repo::new();
    let (head, base) = docs_pr(&repo);
    let calls = Calls::default();

    checked(&repo, &head, &base, 0, &stub(&calls, true, ""));

    let root = calls.borrow()[0].0[10].clone();
    assert!(!Path::new(&root).exists());
    assert_eq!(
        git_in(repo.path(), &["worktree", "list", "--porcelain"])
            .matches("worktree ")
            .count(),
        1
    );
}

#[test]
fn every_changed_path_is_on_its_own_line() {
    let repo = Repo::new();
    let (head, base) = pr_with_files(&repo, &["core/src/a.rs", "core/src/b.rs", "my notes.txt"]);
    let calls = Calls::default();

    checked(&repo, &head, &base, 0, &stub(&calls, true, ""));

    assert_eq!(
        calls.borrow()[0].1,
        "core/src/a.rs\ncore/src/b.rs\nmy notes.txt\n"
    );
}

#[test]
fn a_rust_path_before_a_docs_path_still_derives_the_rust_requirements() {
    let repo = Repo::new();
    let (head, base) = pr_with_files(&repo, &["xtask/src/z.rs", "zz-notes.md"]);
    let (_dir, file) = write_body(&body_text(&head, &head, &base));

    let (lines, code) = body_report(repo.path(), &file, &head, &base, 0, &real_runner).unwrap();

    assert_eq!(code, EXIT_INTRODUCED);
    assert!(
        lines
            .iter()
            .any(|line| line.contains("no mutation-sweep-v1 block")),
        "{lines:?}"
    );
}

#[test]
fn the_head_checkout_is_a_worktree_a_later_run_reaps() {
    let repo = Repo::new();
    let (head, base) = docs_pr(&repo);
    let calls = Calls::default();

    checked(&repo, &head, &base, 0, &stub(&calls, true, ""));

    let root = calls.borrow()[0].0[10].clone();
    let name = Path::new(&root)
        .file_name()
        .unwrap()
        .to_string_lossy()
        .into_owned();
    let pid = std::process::id();
    assert!(
        name.starts_with(&format!("{WORKTREE_PREFIX}{pid}-")),
        "{name}"
    );
}

fn lag_report(lag_lines: &[&str], stranger: bool) -> (Vec<String>, u8) {
    let repo = Repo::new();
    let (evidence, head, base) = moved_main(&repo, "pr-note.txt");
    let evidence = if stranger {
        "0123456789abcdef0123456789abcdef01234567".to_string()
    } else {
        evidence
    };
    let mut text = body_text(&head, &head, &evidence);
    for line in lag_lines {
        text.push_str(&format!("\n{line}\n"));
    }
    let (_dir, file) = write_body(&text);
    let calls = Calls::default();
    let output = format!("Evidence Base {evidence} is not {base}\n");

    let runner = stub(&calls, false, &output);
    let report = body_report(repo.path(), &file, &head, &base, 0, &runner).unwrap();
    report
}

const LAG_PASSED: &str =
    "- Base lag: 3 commits, 2 overlapping files (.rs or manifest overlap: yes; merge-check passed: yes)";
const LAG_ZERO: &str =
    "- Base lag: 3 commits, 0 overlapping files (.rs or manifest overlap: no; merge-check passed: no)";
const LAG_OVERLAP: &str =
    "- Base lag: 3 commits, 2 overlapping files (.rs or manifest overlap: yes; merge-check passed: no)";

#[test]
fn a_base_lag_line_with_a_passing_merge_check_tolerates_a_moved_base() {
    let (lines, code) = lag_report(&[LAG_PASSED], false);

    assert_eq!(
        (lines.last().unwrap().as_str(), code),
        ("pr-body-check: ok", 0)
    );
}

#[test]
fn a_base_lag_line_with_zero_overlap_tolerates_a_moved_base() {
    let (lines, code) = lag_report(&[LAG_ZERO], false);

    assert_eq!(
        (lines.last().unwrap().as_str(), code),
        ("pr-body-check: ok", 0)
    );
}

#[test]
fn a_base_lag_overlap_without_a_passing_merge_check_blocks() {
    assert_eq!(lag_report(&[LAG_OVERLAP], false).1, EXIT_INTRODUCED);
}

#[test]
fn a_missing_base_lag_line_blocks() {
    assert_eq!(lag_report(&[], false).1, EXIT_INTRODUCED);
}

#[test]
fn a_malformed_or_repeated_base_lag_line_blocks() {
    for lines in [
        &["- Base lag: 3 commits (merge-check passed: yes)"][..],
        &["- Base lag: x commits, 2 overlapping files (.rs or manifest overlap: yes; merge-check passed: yes)"][..],
        &["- Base lag: 3 commits, 2 overlapping files (.rs or manifest overlap: yes; merge-check passed: maybe)"][..],
        &[LAG_PASSED, LAG_OVERLAP][..],
    ] {
        assert_eq!(lag_report(lines, false).1, EXIT_INTRODUCED, "{lines:?}");
    }
}

#[test]
fn a_base_lag_line_does_not_tolerate_a_head_that_lacks_the_evidence_base() {
    assert_eq!(lag_report(&[LAG_PASSED], true).1, EXIT_INTRODUCED);
}
