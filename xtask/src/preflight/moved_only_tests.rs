use super::moved_only::skip_reason;

const BASE: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
const HEAD: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";

fn proof(base: &str, head: &str, verdict: &str) -> String {
    format!(
        "## Move proof\n\n- base `{base}`, head `{head}`\n- old files (1): `core/src/read/a.rs`\n- new files (2): `core/src/read/a.rs`, `core/src/read/a/b.rs`\n\n| | lines |\n\n{LISTS}{verdict}\n"
    )
}

const LISTS: &str = "TEST LISTS: LISTS-IDENTICAL (5 before, 5 after)\n\n";

const IDENTICAL: &str =
    "MOVE PROOF: IDENTICAL (units 3 -> 3, rewrapped 0, fns 1 -> 1, tests 0 -> 0)";

fn resolve(reference: &str) -> Result<Option<String>, String> {
    Ok(match reference {
        "origin/main" => Some(BASE.to_string()),
        "HEAD" => Some(HEAD.to_string()),
        _ => None,
    })
}

fn paths(list: &[&str]) -> Vec<String> {
    list.iter().map(|path| path.to_string()).collect()
}

fn check(text: &str, clean: bool, changed: &[&str]) -> Result<String, String> {
    skip_reason(text, resolve, BASE, HEAD, clean, &paths(changed))
}

const MOVED: [&str; 2] = ["core/src/read/a.rs", "core/src/read/a/b.rs"];

#[test]
fn an_identical_proof_covering_the_whole_diff_names_the_proof_head() {
    let reason = check(&proof("origin/main", "HEAD", IDENTICAL), true, &MOVED).unwrap();
    assert_eq!(reason, "moved-only [proof aaaaaaaaaaaa]");
}

#[test]
fn a_proof_without_identical_test_lists_keeps_the_step() {
    let text = proof("origin/main", "HEAD", IDENTICAL).replace(LISTS, "");
    assert!(check(&text, true, &MOVED)
        .unwrap_err()
        .contains("LISTS-IDENTICAL"));
}

#[test]
fn a_different_proof_keeps_the_step() {
    let text = proof(
        "origin/main",
        "HEAD",
        "MOVE PROOF: DIFFERENT (only-old 1, only-new 0)",
    );
    assert!(check(&text, true, &MOVED)
        .unwrap_err()
        .contains("IDENTICAL"));
}

#[test]
fn an_identical_line_that_is_not_last_keeps_the_step() {
    let text = format!("{}\nMore text\n", proof("origin/main", "HEAD", IDENTICAL));
    assert!(check(&text, true, &MOVED).is_err());
}

#[test]
fn a_proof_for_another_base_or_head_keeps_the_step() {
    let stale_base = proof("origin/older", "HEAD", IDENTICAL);
    assert!(check(&stale_base, true, &MOVED)
        .unwrap_err()
        .contains("merge base"));
    let stale_head = proof("origin/main", "HEAD~1", IDENTICAL);
    assert!(check(&stale_head, true, &MOVED)
        .unwrap_err()
        .contains("not HEAD"));
    let worktree = proof("origin/main", "worktree", IDENTICAL);
    assert!(check(&worktree, true, &MOVED).is_err());
}

#[test]
fn a_dirty_work_tree_keeps_the_step() {
    assert!(check(&proof("origin/main", "HEAD", IDENTICAL), false, &MOVED).is_err());
}

#[test]
fn a_moved_file_plus_a_file_the_proof_does_not_name_keeps_the_step() {
    let text = proof("origin/main", "HEAD", IDENTICAL);
    for extra in [
        "core/src/lib.rs",
        "core/tests/read.rs",
        "Cargo.toml",
        "core/Cargo.toml",
        "src/App.tsx",
    ] {
        let changed = [MOVED[0], MOVED[1], extra];
        assert_eq!(
            check(&text, true, &changed).unwrap_err(),
            format!("{extra} changed but the proof does not name it")
        );
    }
}

#[test]
fn docs_and_tooling_beside_a_proven_move_do_not_keep_the_step() {
    let text = proof("origin/main", "HEAD", IDENTICAL);
    let changed = [MOVED[0], MOVED[1], "docs/ci.md", "scripts/x.mjs"];
    assert!(check(&text, true, &changed).is_ok());
    let reads_docs = [MOVED[0], "docs/reference/cli.md"];
    assert!(check(&text, true, &reads_docs).is_ok());
}

#[test]
fn a_named_file_that_is_not_rust_is_not_covered() {
    let text =
        proof("origin/main", "HEAD", IDENTICAL).replace("core/src/read/a/b.rs", "core/Cargo.toml");
    assert!(check(&text, true, &["core/Cargo.toml"]).is_err());
}

#[test]
fn a_proof_without_a_base_line_keeps_the_step() {
    assert!(check(IDENTICAL, true, &MOVED).is_err());
}

pub(super) mod through_git {
    use super::super::other_platform::Gate;
    use super::super::tests::git_fixture::git_in as git;
    use super::super::{moved_only_reason, narrowed_test_reason, parse_args, Options, ParseResult};
    use std::path::Path;

    pub(in crate::preflight) fn options(proof: &Path, extra: &[&str]) -> Options {
        let mut args = vec!["--moved-only".to_string(), proof.display().to_string()];
        args.extend(extra.iter().map(|arg| arg.to_string()));
        match parse_args(&args).unwrap() {
            ParseResult::Run(options) => options,
            ParseResult::Help => unreachable!(),
        }
    }

    pub(in crate::preflight) fn moved_repo() -> (tempfile::TempDir, std::path::PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        git(root, &["init", "-q"]);
        std::fs::write(root.join("a.rs"), "fn a() {}\n").unwrap();
        git(root, &["add", "."]);
        git(root, &["commit", "-qm", "base"]);
        git(root, &["update-ref", "refs/remotes/origin/main", "HEAD"]);
        git(root, &["mv", "a.rs", "b.rs"]);
        git(root, &["commit", "-qam", "move"]);
        let proof = root.join(".git/proof.md");
        std::fs::write(
            &proof,
            "- base `origin/main`, head `HEAD`\n- old files (1): `a.rs`\n- new files (1): `b.rs`\n\nTEST LISTS: LISTS-IDENTICAL (1 before, 1 after)\n\nMOVE PROOF: IDENTICAL (x)\n",
        )
        .unwrap();
        (dir, proof)
    }

    pub(in crate::preflight) fn diff() -> Result<Vec<String>, String> {
        Ok(vec!["a.rs".to_string(), "b.rs".to_string()])
    }

    #[test]
    fn a_committed_proven_move_is_skipped_and_the_reason_is_returned() {
        let (dir, proof) = moved_repo();
        let reason =
            moved_only_reason(dir.path(), &options(&proof, &[]), &diff(), &Gate::Run).unwrap();
        assert!(reason.starts_with("moved-only [proof "));
    }

    #[test]
    fn the_workspace_test_is_skipped_by_the_diff_alone_and_never_by_the_proof() {
        let (_dir, proof) = moved_repo();
        assert!(narrowed_test_reason(&options(&proof, &[]), &diff()).is_none());
        let docs = Ok(vec!["docs/ci.md".to_string()]);
        assert!(narrowed_test_reason(&options(&proof, &[]), &docs)
            .unwrap()
            .starts_with("only paths that cannot affect"));
    }

    #[test]
    fn an_uncommitted_file_all_steps_and_skip_test_each_keep_the_test() {
        let (dir, proof) = moved_repo();
        assert!(moved_only_reason(
            dir.path(),
            &options(&proof, &["--all-steps"]),
            &diff(),
            &Gate::Run
        )
        .is_none());
        assert!(moved_only_reason(
            dir.path(),
            &options(&proof, &["--skip", "test"]),
            &diff(),
            &Gate::Run
        )
        .is_none());
        std::fs::write(dir.path().join("b.rs"), "fn b() {}\n").unwrap();
        assert!(
            moved_only_reason(dir.path(), &options(&proof, &[]), &diff(), &Gate::Run).is_none()
        );
    }

    #[test]
    fn an_unreadable_proof_or_diff_keeps_the_test() {
        let (dir, proof) = moved_repo();
        let missing = dir.path().join("nope.md");
        assert!(
            moved_only_reason(dir.path(), &options(&missing, &[]), &diff(), &Gate::Run).is_none()
        );
        let failed = Err("no diff".to_string());
        assert!(
            moved_only_reason(dir.path(), &options(&proof, &[]), &failed, &Gate::Run).is_none()
        );
    }

    #[test]
    fn the_flag_needs_a_file_and_the_full_profile() {
        assert!(parse_args(&["--moved-only".to_string()]).is_err());
        let fast = ["--profile", "fast", "--moved-only", "p.md"].map(String::from);
        assert!(parse_args(&fast).unwrap_err().contains("full profile"));
    }
}
