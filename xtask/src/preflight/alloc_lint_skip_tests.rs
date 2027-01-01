use super::diff_skip::diff_skip_reason;

fn skipped(paths: &[&str]) -> bool {
    let diff = Ok(paths.iter().map(|p| p.to_string()).collect());
    diff_skip_reason("alloc-lint", &diff).is_some()
}

#[test]
fn paths_outside_the_scanned_trees_skip_the_step() {
    for path in [
        "docs/ci.md",
        "src/App.tsx",
        "cli/src/main.rs",
        "core/Cargo.toml",
        "core/tests/a.rs",
        "core/src/notes.md",
        "iqleb-image/Cargo.toml",
        "src-tauri/src/lib.rs",
        "xtask/src/preflight.rs",
        "corecore/src/a.rs",
    ] {
        assert!(skipped(&[path]), "{path}");
    }
}

#[test]
fn a_rust_file_under_a_scanned_tree_runs_the_step() {
    for path in [
        "core/src/read/a.rs",
        "iqleb-image/src/a.rs",
        "core/src/lib.rs",
    ] {
        assert!(!skipped(&[path]), "{path}");
    }
}

#[test]
fn the_allowlist_and_the_lint_itself_run_the_step() {
    for path in [
        ".agents/policy/alloc-lint-allowlist.txt",
        "xtask/src/alloc_lint.rs",
        "xtask/src/alloc_lint/bound.rs",
    ] {
        assert!(!skipped(&[path]), "{path}");
    }
}

#[test]
fn one_scanned_path_among_others_runs_the_step() {
    assert!(!skipped(&["docs/ci.md", "core/src/a.rs"]));
}

#[test]
fn an_empty_or_unreadable_diff_runs_the_step() {
    assert!(diff_skip_reason("alloc-lint", &Ok(Vec::new())).is_none());
    assert!(diff_skip_reason("alloc-lint", &Err("no git".to_string())).is_none());
}

fn staged_skip(paths: &[&str], merging: bool) -> bool {
    let staged: Vec<String> = paths.iter().map(|p| p.to_string()).collect();
    super::fast::alloc_lint_skip(&staged, merging).is_some()
}

#[test]
fn staged_paths_outside_the_scanned_trees_skip_the_fast_step() {
    assert!(staged_skip(
        &["docs/ci.md", "src/App.tsx", "core/tests/a.rs"],
        false
    ));
    assert!(staged_skip(&["xtask/src/preflight.rs"], false));
}

#[test]
fn a_staged_scanned_path_runs_the_fast_step() {
    for path in [
        "core/src/read/a.rs",
        "iqleb-image/src/a.rs",
        ".agents/policy/alloc-lint-allowlist.txt",
        "xtask/src/alloc_lint/bound.rs",
    ] {
        assert!(!staged_skip(&["docs/ci.md", path], false), "{path}");
    }
}

#[test]
fn an_empty_stage_or_a_merge_runs_the_fast_step() {
    assert!(!staged_skip(&[], false));
    assert!(!staged_skip(&["docs/ci.md"], true));
}
