use std::cell::RefCell;

use super::support::*;
use super::*;
use crate::merge_check::select::SOURCE_TARGETS;

fn args(heads: &[&str], bisect: bool) -> BatchArgs {
    BatchArgs {
        bisect,
        ..batch_args(heads)
    }
}

fn landed_tree(repo: &Repo, heads: &[&str]) -> String {
    git_in(repo.path(), &["checkout", "-q", "-b", "landing", "main"]);
    for head in heads {
        git_in(repo.path(), &["merge", "-q", "--no-ff", "-m", "land", head]);
    }
    let tree = git_in(repo.path(), &["rev-parse", "HEAD^{tree}"]);
    repo.checkout("main");
    git_in(repo.path(), &["branch", "-q", "-D", "landing"]);
    tree
}

fn report(repo: &Repo, heads: &[&str], bisect: bool) -> Result<(Vec<String>, u8), String> {
    batch_report(
        repo.path(),
        &args(heads, bisect),
        &lint_steps(),
        None,
        &file_runner,
        &no_body,
    )
}

fn base_prefix(repo: &Repo) -> String {
    git_in(repo.path(), &["rev-parse", "--short=8", "origin/main"])
}

fn ceil_log2(n: usize) -> usize {
    n.next_power_of_two().trailing_zeros() as usize
}

#[test]
fn one_head_passes_with_the_tree_that_lands() {
    let repo = Repo::new();
    let a = branch(&repo, "a", "a.txt", "a");
    repo.publish_main();

    let (lines, code) = report(&repo, &["a"], false).unwrap();

    assert_eq!(code, 0);
    let tree = landed_tree(&repo, &["a"]);
    assert_eq!(
        lines.last().unwrap(),
        &format!(
            "BATCH {}+1: merged tree {tree}, heads {a}, PASS",
            base_prefix(&repo)
        )
    );
    assert_eq!(lines.iter().filter(|l| l.starts_with("BATCH")).count(), 1);
}

#[test]
fn two_heads_on_different_files_print_one_line_in_the_order_given() {
    let repo = Repo::new();
    let a = branch(&repo, "a", "a.txt", "a");
    let b = branch(&repo, "b", "b.txt", "b");
    repo.publish_main();

    let (lines, code) = report(&repo, &["b", "a"], false).unwrap();

    assert_eq!(code, 0);
    let tree = landed_tree(&repo, &["b", "a"]);
    assert_eq!(tree, landed_tree(&repo, &["a", "b"]));
    assert_eq!(
        lines.last().unwrap(),
        &format!(
            "BATCH {}+2: merged tree {tree}, heads {b} {a}, PASS",
            base_prefix(&repo)
        )
    );
}

#[test]
fn heads_are_merged_with_no_ff_in_order_under_a_neutral_identity() {
    let repo = Repo::new();
    let a = branch(&repo, "a", "a.txt", "a");
    let b = branch(&repo, "b", "b.txt", "b");
    repo.publish_main();
    let seen = RefCell::new(Vec::new());
    let plan = |dir: &Path, base_sha: &str, _: &[String]| {
        let range = format!("{base_sha}..HEAD");
        let log =
            |format: &str| git_in(dir, &["log", "--first-parent", "--reverse", format, &range]);
        seen.borrow_mut().push((
            log("--format=%s"),
            log("--format=%ae %ce"),
            log("--format=%P"),
            log("--format=%b"),
        ));
        Ok(TestPlan {
            steps: Vec::new(),
            note: "tests: 0 selected".to_string(),
            complete: true,
        })
    };
    let mut batch = args(&["a", "b"], false);
    batch.tests = true;

    batch_report(
        repo.path(),
        &batch,
        &[],
        Some(&plan),
        &file_runner,
        &no_body,
    )
    .unwrap();

    let seen = seen.borrow();
    let (subjects, emails, parents, bodies) = &seen[0];
    assert_eq!(subjects, &format!("Merge {a}\nMerge {b}"));
    assert_eq!(
        emails,
        &["merge-check@iqleb.invalid merge-check@iqleb.invalid"; 2].join("\n")
    );
    assert!(parents.lines().all(|line| line.split(' ').count() == 2));
    assert!(bodies.is_empty());
}

#[test]
fn the_neutral_identity_wins_over_exported_git_identity_variables() {
    let output = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "merge_check::tests::batch_run::heads_are_merged_with_no_ff_in_order_under_a_neutral_identity",
        ])
        .env("GIT_AUTHOR_NAME", "x")
        .env("GIT_AUTHOR_EMAIL", "x@example.invalid")
        .env("GIT_COMMITTER_NAME", "x")
        .env("GIT_COMMITTER_EMAIL", "x@example.invalid")
        .stdin(Stdio::null())
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&output.stdout);
    assert!(text.contains("1 passed; 0 failed"), "{text}");
}

#[test]
fn a_head_that_conflicts_with_an_earlier_head_exits_with_the_conflict_code() {
    let repo = Repo::new();
    let a = branch(&repo, "a", "seed", "a side");
    branch(&repo, "b", "other.txt", "b");
    let c = branch(&repo, "c", "seed", "c side");
    repo.publish_main();

    let (lines, code) = report(&repo, &["a", "b", "c"], false).unwrap();

    assert_eq!(code, EXIT_CONFLICT);
    assert_eq!(
        lines.last().unwrap(),
        &format!("batch conflict: {c} with {a} in seed")
    );
    assert!(!lines.iter().any(|line| line.starts_with("BATCH")));
}

#[test]
fn a_head_that_conflicts_with_origin_main_names_it() {
    let repo = Repo::new();
    branch(&repo, "a", "a.txt", "a");
    let c = branch(&repo, "c", "seed", "c side");
    commit_file(repo.path(), "seed", "main side");
    repo.publish_main();

    let (lines, code) = report(&repo, &["a", "c"], false).unwrap();

    assert_eq!(code, EXIT_CONFLICT);
    assert_eq!(
        lines.last().unwrap(),
        &format!("batch conflict: {c} with origin/main in seed")
    );
}

#[test]
fn the_conflict_run_leaves_no_trace() {
    let repo = Repo::new();
    branch(&repo, "a", "seed", "a side");
    branch(&repo, "c", "seed", "c side");
    repo.publish_main();
    let head = git_in(repo.path(), &["rev-parse", "HEAD"]);

    report(&repo, &["a", "c"], false).unwrap();

    assert_untouched(&repo, "main", &head);
}

#[test]
fn a_duplicate_head_is_refused_even_under_another_name() {
    let repo = Repo::new();
    let a = branch(&repo, "a", "a.txt", "a");
    repo.publish_main();

    for heads in [["a", "a"], ["a", a.as_str()]] {
        let error = report(&repo, &heads, false).unwrap_err();
        assert_eq!(error, format!("duplicate head {a}"));
    }
}

#[test]
fn a_head_already_in_origin_main_is_skipped_with_a_note() {
    let repo = Repo::new();
    let merged = branch(&repo, "merged", "m.txt", "m");
    git_in(
        repo.path(),
        &["merge", "-q", "--no-ff", "-m", "land", "merged"],
    );
    let b = branch(&repo, "b", "b.txt", "b");
    repo.publish_main();

    let (lines, code) = report(&repo, &["merged", "b"], false).unwrap();

    assert_eq!(code, 0);
    assert!(lines.contains(&format!("skipped {merged}: already in origin/main")));
    assert!(lines.last().unwrap().contains("+1: merged tree"));
    assert!(lines.last().unwrap().contains(&format!("heads {b}, PASS")));
}

#[test]
fn only_heads_already_in_origin_main_leave_nothing_to_test() {
    let repo = Repo::new();
    branch(&repo, "merged", "m.txt", "m");
    git_in(
        repo.path(),
        &["merge", "-q", "--no-ff", "-m", "land", "merged"],
    );
    repo.publish_main();

    let error = report(&repo, &["merged"], false).unwrap_err();

    assert_eq!(
        error,
        "no head to merge: every head is already in origin/main"
    );
}

#[test]
fn a_head_that_was_never_fetched_is_refused_clearly() {
    let repo = Repo::new();
    repo.publish_main();
    let missing = "0123456789abcdef0123456789abcdef01234567";

    let error = report(&repo, &[missing], false).unwrap_err();

    assert_eq!(
        error,
        format!("head {missing} is not available locally; run `git fetch origin {missing}` first")
    );
}

#[test]
fn a_failure_the_base_has_too_is_inherited_and_not_attributed_to_a_head() {
    let repo = Repo::new();
    commit_file(repo.path(), "fmt.txt", &diag("unused", "src/a.rs", 3));
    branch(&repo, "a", "a.txt", "a");
    branch(&repo, "b", "b.txt", "b");
    repo.publish_main();

    let (lines, code) = report(&repo, &["a", "b"], true).unwrap();

    assert_eq!(code, 0);
    assert!(lines.contains(&"inherited fmt".to_string()));
    assert!(lines.last().unwrap().ends_with(", PASS"));
    assert!(!lines.iter().any(|line| line.starts_with("bisect:")));
}

#[test]
fn a_failure_the_heads_add_fails_the_batch_with_the_step_and_exit_one() {
    let repo = Repo::new();
    branch(&repo, "a", "a.txt", "a");
    branch(&repo, "b", "fmt.txt", &diag("unused", "src/a.rs", 3));
    repo.publish_main();

    let (lines, code) = report(&repo, &["a", "b"], false).unwrap();

    assert_eq!(code, EXIT_INTRODUCED);
    assert!(lines.contains(&"introduced fmt".to_string()));
    assert!(lines.last().unwrap().ends_with(", FAIL fmt"));
    assert!(!lines.iter().any(|line| line.starts_with("bisect:")));
}

#[test]
fn bisect_names_the_failing_head_among_one_two_three_and_five() {
    for count in [1usize, 2, 3, 5] {
        for culprit in 0..count {
            let repo = Repo::new();
            let mut names = Vec::new();
            let mut shas = Vec::new();
            for index in 0..count {
                let name = format!("h{index}");
                let (path, content) = if index == culprit {
                    ("fmt.txt".to_string(), diag("unused", "src/a.rs", 3))
                } else {
                    (format!("f{index}.txt"), index.to_string())
                };
                shas.push(branch(&repo, &name, &path, &content));
                names.push(name);
            }
            repo.publish_main();
            let heads: Vec<&str> = names.iter().map(String::as_str).collect();

            let (lines, code) = report(&repo, &heads, true).unwrap();

            assert_eq!(code, EXIT_INTRODUCED, "{count}/{culprit}");
            let line = lines
                .iter()
                .find(|line| line.starts_with("bisect: ") && line.contains("introduced"))
                .unwrap();
            let runs: usize = line
                .rsplit('(')
                .next()
                .unwrap()
                .split(' ')
                .next()
                .unwrap()
                .parse()
                .unwrap();
            assert_eq!(
                line,
                &format!(
                    "bisect: {} introduced the failure ({runs} extra runs)",
                    shas[culprit]
                ),
                "{count}/{culprit}"
            );
            assert!(runs <= ceil_log2(count), "{count}/{culprit}: {runs}");
            let others: Vec<&str> = shas
                .iter()
                .map(String::as_str)
                .filter(|s| *s != shas[culprit])
                .collect();
            assert_eq!(
                lines.iter().any(|l| l.starts_with("bisect: rerun")),
                !others.is_empty()
            );
            if !others.is_empty() {
                assert!(lines.last().unwrap().ends_with(&others.join(" ")));
            }
        }
    }
}

#[test]
fn bisect_costs_no_extra_run_for_one_head_and_one_for_two() {
    let repo = Repo::new();
    branch(&repo, "bad", "fmt.txt", &diag("unused", "src/a.rs", 3));
    branch(&repo, "good", "ok.txt", "ok");
    repo.publish_main();

    let (one, _) = report(&repo, &["bad"], true).unwrap();
    let (two, _) = report(&repo, &["good", "bad"], true).unwrap();

    assert!(one.iter().any(|l| l.ends_with("(0 extra runs)")), "{one:?}");
    assert!(two.iter().any(|l| l.ends_with("(1 extra runs)")), "{two:?}");
}

#[test]
fn the_test_selection_is_the_union_of_every_heads_changed_paths() {
    let repo = Repo::new();
    commit_file(
        repo.path(),
        "core/Cargo.toml",
        &std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../core/Cargo.toml"))
            .unwrap(),
    );
    branch(&repo, "w", "core/src/write/x.rs", "x");
    branch(&repo, "r", "core/src/read/y.rs", "y");
    repo.publish_main();
    let target = warm_target();
    let ran = RefCell::new(Vec::new());
    let runner = |dir: &Path, step: &Step| {
        ran.borrow_mut().push(step.name);
        file_runner(dir, step)
    };
    let plan = |dir: &Path, base_sha: &str, heads: &[String]| {
        batch_test_plan(dir, target.path(), base_sha, heads)
    };
    let mut batch = args(&["w", "r"], false);
    batch.tests = true;

    let (lines, code) = batch_report(
        repo.path(),
        &batch,
        &lint_steps(),
        Some(&plan),
        &runner,
        &no_body,
    )
    .unwrap();

    let union: std::collections::BTreeSet<&str> = SOURCE_TARGETS
        .iter()
        .flat_map(|source| source.targets.iter().chain(source.filters).copied())
        .collect();
    assert_eq!(code, 0);
    assert!(lines.contains(&format!("tests: {} modules selected", union.len())));
    assert_eq!(
        ran.borrow()
            .iter()
            .filter(|n| **n == "tests-targets")
            .count(),
        1
    );
}

#[test]
fn bisect_refuses_a_prefix_that_no_longer_merges() {
    let repo = Repo::new();
    let a = branch(&repo, "a", "seed", "a side");
    let b = branch(&repo, "b", "other.txt", "b");
    let c = branch(&repo, "c", "seed", "c side");
    repo.publish_main();
    let base_sha = git_in(repo.path(), &["rev-parse", "origin/main"]);

    let result = bisect(
        repo.path(),
        "main",
        &base_sha,
        &[a, c.clone(), b],
        &lint_steps(),
        None,
        &file_runner,
    );

    assert_eq!(
        result.unwrap_err(),
        format!("bisect: {c} conflicts in a prefix that merged")
    );
}

fn test_result_runner(_: &Path, _: &Step) -> Outcome {
    Outcome {
        ok: true,
        output: "test result: ok. 3 passed; 0 failed; 0 ignored\n".to_string(),
    }
}

#[test]
fn the_ran_count_prints_only_for_a_complete_plan_that_ran_tests() {
    let repo = Repo::new();
    branch(&repo, "a", "a.txt", "a");
    repo.publish_main();
    let mut batch = batch_args(&["a"]);
    batch.tests = true;
    let report = |complete: bool, runner: &dyn Fn(&Path, &Step) -> Outcome| {
        let plan = |_: &Path, _: &str, _: &[String]| {
            Ok(TestPlan {
                steps: Vec::new(),
                note: "tests: note".to_string(),
                complete,
            })
        };
        let steps = lint_steps();
        batch_report(repo.path(), &batch, &steps, Some(&plan), runner, &no_body)
            .unwrap()
            .0
    };

    let ran = report(true, &test_result_runner);
    assert!(ran.contains(&"tests: 6 ran".to_string()), "{ran:?}");
    for (case, lines) in [
        ("incomplete plan", report(false, &file_runner)),
        ("no test ran", report(true, &file_runner)),
    ] {
        assert!(
            !lines.iter().any(|line| line.ends_with(" ran")),
            "{case}: {lines:?}"
        );
    }
}

#[test]
fn a_step_that_dirties_a_file_the_base_lacks_does_not_block_the_base_rerun() {
    let repo = Repo::new();
    branch(&repo, "a", "a.txt", "a");
    repo.publish_main();
    let dirtying = |dir: &Path, step: &Step| {
        if step.name == "fmt" && dir.join("a.txt").exists() {
            std::fs::write(dir.join("a.txt"), "dirty").unwrap();
            return Outcome {
                ok: false,
                output: diag("unused", "src/a.rs", 3),
            };
        }
        file_runner(dir, step)
    };

    let (lines, code) = batch_report(
        repo.path(),
        &args(&["a"], false),
        &lint_steps(),
        None,
        &dirtying,
        &no_body,
    )
    .unwrap();

    assert_eq!(code, EXIT_INTRODUCED);
    assert!(lines.contains(&"introduced fmt".to_string()), "{lines:?}");
}
