use std::path::Path;
use std::process::{Command, Output, Stdio};

const ALLOWLIST: &str = ".agents/policy/alloc-lint-allowlist.txt";
const SOURCE: &str = "fn f(n: usize) {\n    let v = Vec::with_capacity(n);\n}\n";
const OLD: &str = "# entries: 1\ncore/src/a.rs:let v = Vec::with_capacity(n)  # reviewed\n";
const NEW: &str = "# entries: 1\ncore/src/b.rs:let v = Vec::with_capacity(n)  # reviewed\n";

fn checkout(allowlist: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    for (path, body) in [
        ("core/src/b.rs", SOURCE),
        ("iqleb-image/src/lib.rs", ""),
        (ALLOWLIST, allowlist),
    ] {
        let full = dir.path().join(path);
        std::fs::create_dir_all(full.parent().unwrap()).unwrap();
        std::fs::write(full, body).unwrap();
    }
    dir
}

fn alloc_lint(root: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_xtask"))
        .arg("alloc-lint")
        .args(args)
        .env("CARGO_MANIFEST_DIR", root.join("xtask"))
        .stdin(Stdio::null())
        .output()
        .expect("run xtask")
}

fn allowlist(root: &Path) -> String {
    std::fs::read_to_string(root.join(ALLOWLIST)).unwrap()
}

#[test]
fn rewrite_moves_repaths_the_entry_prints_it_and_then_the_lint_passes() {
    let dir = checkout(OLD);
    assert!(!alloc_lint(dir.path(), &[]).status.success());
    let output = alloc_lint(dir.path(), &["--rewrite-moves"]);
    assert!(output.status.success());
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "alloc-lint: moved core/src/a.rs -> core/src/b.rs: let v = Vec::with_capacity(n)\n"
    );
    assert_eq!(allowlist(dir.path()), NEW);
    assert!(alloc_lint(dir.path(), &[]).status.success());
}

#[test]
fn rewrite_moves_with_nothing_to_move_prints_nothing_and_changes_nothing() {
    let dir = checkout(NEW);
    for args in [
        &["--rewrite-moves"][..],
        &["--rewrite-moves", "--fail-if-rewritten"],
    ] {
        let output = alloc_lint(dir.path(), args);
        assert!(output.status.success(), "{args:?}");
        assert!(output.stdout.is_empty(), "{args:?}");
    }
    assert_eq!(allowlist(dir.path()), NEW);
}

#[test]
fn fail_if_rewritten_fails_naming_the_allowlist_after_rewriting_it() {
    let dir = checkout(OLD);
    let output = alloc_lint(dir.path(), &["--rewrite-moves", "--fail-if-rewritten"]);
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains(ALLOWLIST), "{stderr}");
    assert_eq!(allowlist(dir.path()), NEW);
}

#[test]
fn fail_if_rewritten_is_only_a_flag_after_rewrite_moves() {
    let dir = checkout(OLD);
    for args in [
        &["--fail-if-rewritten"][..],
        &["--print", "--fail-if-rewritten"],
        &["--rewrite-moves", "--bogus"],
    ] {
        assert!(!alloc_lint(dir.path(), args).status.success(), "{args:?}");
        assert_eq!(allowlist(dir.path()), OLD, "{args:?}");
    }
}
