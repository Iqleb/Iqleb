use std::path::Path;

use super::full::{node_suites_run, run_cargo_lane, TestRun};
use super::inert_prose::{reason, AUDITED_GUIDES, KNOWN_LINES};
use super::tests::argument_parsing::defaults;
use super::tests::git_fixture::git_in;
use super::*;

const GUIDE: &str = AUDITED_GUIDES[0];
const BASE_TEXT: &str = "# Guide\n\nRun `cargo test` first.\n\n```sh\ncargo test\n```\n\n- item\n\n        indented\n\n> quoted\n";

fn write(root: &Path, path: &str, text: &str) {
    let path = root.join(path);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn commit(root: &Path, message: &str) -> String {
    git_in(root, &["add", "-A"]);
    git_in(root, &["commit", "--quiet", "--allow-empty", "-m", message]);
    git_in(root, &["rev-parse", "HEAD"])
}

fn repo(files: &[&str]) -> (tempfile::TempDir, String) {
    let repo = tempfile::tempdir().unwrap();
    git_in(repo.path(), &["init", "--quiet"]);
    git_in(repo.path(), &["config", "core.autocrlf", "false"]);
    for file in files {
        write(repo.path(), file, BASE_TEXT);
    }
    let base = commit(repo.path(), "base");
    (repo, base)
}

fn gate() -> Options {
    Options {
        merged: true,
        affected: true,
        ..defaults()
    }
}

fn reworded() -> String {
    BASE_TEXT.replace("first.", "before pushing, as `cargo xtask preflight` does.")
}

fn changed(root: &Path, base: &str) -> Result<Vec<String>, String> {
    let names = git_in(root, &["diff", "--name-only", "--no-renames", base]);
    Ok(names.lines().map(str::to_string).collect())
}

fn proven(root: &Path, base: &str) -> bool {
    let diff = changed(root, base);
    reason(root, &gate(), &Ok(base.to_string()), &diff).is_some()
}

fn proven_after(files: &[&str], change: impl FnOnce(&Path)) -> bool {
    let (repo, base) = repo(files);
    change(repo.path());
    commit(repo.path(), "change");
    proven(repo.path(), &base)
}

fn proven_text(text: &str) -> bool {
    proven_after(&[GUIDE], |root| write(root, GUIDE, text))
}

#[test]
fn reworded_contributor_prose_is_proven_inert_and_marked_diff_safe() {
    let (repo, base) = repo(&[GUIDE]);
    write(repo.path(), GUIDE, &reworded());
    commit(repo.path(), "change");
    let diff = changed(repo.path(), &base);
    let reason = reason(repo.path(), &gate(), &Ok(base), &diff).unwrap();
    assert!(reason.ends_with("[diff-safe]"), "{reason}");
}

#[test]
fn a_change_to_code_markup_or_headings_is_not_inert() {
    for (from, to) in [
        ("cargo test\n```", "cargo test --all\n```"),
        ("```sh", "```bash"),
        ("        indented", "        changed"),
        ("> quoted", "> requoted"),
        ("- item", "- item <br>"),
        ("- item", "- <pre>\n  body\n  </pre>"),
        ("# Guide", "# Manual"),
        ("- item", "```\n- item"),
        ("first.", "first.\n\n```sh\nrm x\n```"),
        ("first.", "first. <!-- hidden -->"),
        ("first.", "first.\n==="),
        ("first.", "first (#12)."),
        ("- item", "- ```sh\n  rm x\n  ```"),
        ("- item", "1. ~~~\n   rm x\n   ~~~"),
    ] {
        assert!(BASE_TEXT.contains(from), "{from}");
        assert!(!proven_text(&BASE_TEXT.replacen(from, to, 1)), "{to}");
    }
}

#[test]
fn a_change_to_where_an_issue_number_ends_is_not_inert() {
    for (before, after) in [
        ("#123", "#123abc"),
        ("#123", "#123_"),
        ("#123abc", "#123"),
        ("#123.", "#123x."),
    ] {
        let (repo, _) = repo(&[GUIDE]);
        write(repo.path(), GUIDE, &format!("# Guide\n\nsee {before}\n"));
        let base = commit(repo.path(), "before");
        write(repo.path(), GUIDE, &format!("# Guide\n\nsee {after}\n"));
        commit(repo.path(), "after");
        assert!(!proven(repo.path(), &base), "{before} -> {after}");
    }
}

#[test]
fn every_path_outside_contributor_prose_keeps_the_full_checks() {
    for path in [
        "README.md",
        "AGENTS.md",
        "docs/ci.md",
        "docs/README.md",
        "docs/changes/README.md",
        "docs/contributing/table.tsv.txt",
        "scripts/a.mjs",
        "scripts/ci/fixtures/a.md",
        "core/tests/fixtures/markdown/a.md",
        "xtask/src/main.rs",
        "Cargo.toml",
        ".claude/skills/a/SKILL.md",
    ]
    .into_iter()
    .chain([
        "docs/contributing/workflow.md",
        "docs/contributing/merge-failures.md",
    ]) {
        let alone = proven_after(&[path], |root| write(root, path, &reworded()));
        assert!(!alone, "{path}");
        let mixed = proven_after(&[GUIDE, path], |root| {
            write(root, GUIDE, &reworded());
            write(root, path, &reworded());
        });
        assert!(!mixed, "mixed with {path}");
    }
}

#[test]
fn a_changed_html_body_between_unchanged_tags_is_not_inert() {
    for tag in ["pre", "script", "div"] {
        let (repo, _) = repo(&[GUIDE]);
        let page = |body: &str| format!("# Guide\n\n<{tag}>\n{body}\n</{tag}>\n");
        write(repo.path(), GUIDE, &page("cargo test"));
        let base = commit(repo.path(), "html");
        write(repo.path(), GUIDE, &page("cargo clean"));
        commit(repo.path(), "body");
        assert!(!proven(repo.path(), &base), "{tag}");
    }
}

#[test]
fn an_added_deleted_renamed_or_mode_changed_doc_is_not_inert() {
    let other = "docs/contributing/resolver-brief.md";
    assert!(!proven_after(&[GUIDE], |root| write(root, other, "new\n")));
    assert!(!proven_after(&[GUIDE, other], |root| {
        std::fs::remove_file(root.join(other)).unwrap()
    }));
    assert!(!proven_after(&[GUIDE], |root| {
        git_in(root, &["mv", GUIDE, other]);
    }));
    assert!(!proven_after(&[GUIDE], |root| {
        write(root, GUIDE, &reworded());
        git_in(root, &["config", "core.filemode", "false"]);
        git_in(root, &["add", GUIDE]);
        git_in(root, &["update-index", "--chmod=+x", GUIDE]);
        git_in(root, &["commit", "--quiet", "-m", "mode"]);
    }));
}

#[test]
fn an_empty_or_unreadable_diff_is_not_inert() {
    assert!(!proven_after(&[GUIDE], |_| ()));
    let (repo, base) = repo(&[GUIDE]);
    write(repo.path(), GUIDE, &reworded());
    commit(repo.path(), "change");
    let diff = changed(repo.path(), &base);
    for unreadable in [Err("no base".to_string()), Ok("0".repeat(40))] {
        assert_eq!(reason(repo.path(), &gate(), &unreadable, &diff), None);
    }
    let base = Ok(base);
    for drifted in [
        Err("no diff".to_string()),
        Ok(Vec::new()),
        Ok(vec![GUIDE.to_string(), "README.md".to_string()]),
    ] {
        assert_eq!(reason(repo.path(), &gate(), &base, &drifted), None);
    }
}

#[test]
fn a_dirty_or_untracked_worktree_keeps_the_full_checks() {
    for path in [GUIDE, "untracked.txt"] {
        let (repo, base) = repo(&[GUIDE]);
        write(repo.path(), GUIDE, &reworded());
        commit(repo.path(), "change");
        write(repo.path(), path, "later\n");
        let diff = Ok(vec![GUIDE.to_string()]);
        assert_eq!(
            reason(repo.path(), &gate(), &Ok(base), &diff),
            None,
            "{path}"
        );
    }
}

#[test]
fn a_reader_already_on_the_base_keeps_the_full_checks() {
    for reader in ["scripts/a.mjs", "xtask/tests/a.rs", "addons/a/tests/a.rs"] {
        let (repo, _) = repo(&[GUIDE]);
        write(repo.path(), reader, "read developer-commands.md\n");
        let base = commit(repo.path(), "reader on the base");
        write(repo.path(), GUIDE, &reworded());
        commit(repo.path(), "change");
        assert!(!proven(repo.path(), &base), "{reader}");
    }
}

#[test]
fn only_the_exact_known_mention_lines_are_accepted() {
    for (path, line) in KNOWN_LINES {
        for (text, expected) in [
            (format!("  {line}\n"), true),
            (format!("{line} read developer-commands\n"), false),
            (format!("{line}\nread developer-commands.md\n"), false),
        ] {
            let (repo, _) = repo(&[GUIDE]);
            write(repo.path(), path, &text);
            let base = commit(repo.path(), "mention");
            write(repo.path(), GUIDE, &reworded());
            commit(repo.path(), "change");
            assert_eq!(proven(repo.path(), &base), expected, "{path}: {text}");
        }
    }
}

#[test]
fn the_node_runner_audits_the_same_guides() {
    let script = include_str!("../../../scripts/ci/node-suites.mjs");
    let list = AUDITED_GUIDES
        .iter()
        .map(|guide| format!("\"{guide}\""))
        .collect::<Vec<_>>()
        .join(", ");
    assert!(script.contains(&format!("export const PROSE_GUIDES = [{list}];")));
}

#[test]
fn only_the_affected_merged_gate_narrows() {
    let (repo, base) = repo(&[GUIDE]);
    write(repo.path(), GUIDE, &reworded());
    commit(repo.path(), "change");
    let diff = changed(repo.path(), &base);
    let base = Ok(base);
    for options in [
        Options {
            merged: false,
            ..gate()
        },
        Options {
            affected: false,
            ..gate()
        },
        Options {
            all_steps: true,
            ..gate()
        },
        Options {
            skip: vec!["docs-lint".to_string()],
            ..gate()
        },
    ] {
        assert_eq!(
            reason(repo.path(), &options, &base, &diff),
            None,
            "{options:?}"
        );
    }
}

#[test]
fn a_proven_diff_skips_the_test_step_and_runs_only_the_integrity_suites() {
    let marked = "only inert contributor prose changed vs origin/main [diff-safe]".to_string();
    assert_eq!(node_suites_run(Some(&marked)), "prose");
    assert_eq!(node_suites_run(None), "selected");

    let root = tempfile::tempdir().unwrap();
    let diff = Ok(vec![GUIDE.to_string()]);
    let options = gate();
    let mut results = Vec::new();
    run_cargo_lane(
        Cargo {
            repo_root: root.path(),
            target_dir: root.path(),
            check_jobs: None,
        },
        &options,
        &diff,
        &disk::plan(&options, &diff),
        false,
        TestRun {
            threads: None,
            carried: None,
            affected: None,
            inert: Some(marked.clone()),
        },
        &mut results,
    );
    let test = results.iter().find(|result| result.name == "test").unwrap();
    assert!(matches!(&test.outcome, Outcome::Skip(reason) if *reason == marked));
    assert!(results.iter().all(|result| result.name != "test-workspace"));
    assert!(results
        .iter()
        .all(|result| matches!(result.outcome, Outcome::Skip(_))));
}

#[test]
fn rewording_a_list_with_more_inline_identifiers_is_inert() {
    let (repo, _) = repo(&[GUIDE]);
    write(
        repo.path(),
        GUIDE,
        "the crates (`iqleb-formats` and\n`iqleb-image`) read it (#7720).\n\n- Start them with\n  `node scripts/watch-command.mjs --heavy`.\n  A preflight that\n  you start directly does not yet (#7723).\n",
    );
    let base = commit(repo.path(), "before");
    write(
        repo.path(),
        GUIDE,
        "the crates (`iqleb-addon-author`,\n`iqleb-formats` and `iqleb-image`) read it (#7720).\n\n- Start them with\n  `node scripts/watch-command.mjs --heavy`.\n  The commit gate and `cargo xtask preflight` take the slot\n  automatically (#7723).\n",
    );
    commit(repo.path(), "after");
    assert!(proven(repo.path(), &base));
}
