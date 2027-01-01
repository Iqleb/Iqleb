use std::path::Path;
use std::process::{Command, Output, Stdio};

use crate::common::git::git;

const SITE: &str = "pub fn f(n: usize) -> Vec<u8> {\n    Vec::with_capacity(n)\n}\n";

fn alloc_lint(checkout: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_xtask"))
        .current_dir(checkout)
        .env("CARGO_MANIFEST_DIR", checkout.join("xtask"))
        .arg("alloc-lint")
        .args(args)
        .stdin(Stdio::null())
        .output()
        .expect("run xtask")
}

fn write(checkout: &Path, path: &str, text: &str) {
    let file = checkout.join(path);
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(file, text).unwrap();
}

fn commit(checkout: &Path, site: bool, entries: &str, count: usize) -> String {
    write(checkout, "iqleb-image/src/lib.rs", "");
    write(checkout, "core/src/a.rs", if site { SITE } else { "" });
    write(
        checkout,
        ".agents/policy/alloc-lint-allowlist.txt",
        &format!("# entries: {count}\n# growth: #1\n{entries}"),
    );
    git(checkout, &["add", "-A"]);
    git(checkout, &["commit", "-q", "-m", "state"]);
    git(checkout, &["rev-parse", "HEAD"])
}

fn checkout_behind_a_burned_down_main() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    git(root, &["init", "-q", "-b", "main"]);
    write(
        root,
        ".agents/policy/alloc-lint-allowlist.txt",
        "# entries: 0\n",
    );
    write(root, "core/src/a.rs", SITE);
    write(root, "iqleb-image/src/lib.rs", "");
    let printed = alloc_lint(root, &["--print"]);
    assert!(printed.status.success());
    let entries = String::from_utf8_lossy(&printed.stdout).to_string();
    let branch_point = commit(root, true, &entries, 1);
    let burned_down = commit(root, false, "", 0);
    git(
        root,
        &["update-ref", "refs/remotes/origin/main", &burned_down],
    );
    git(root, &["checkout", "-q", "--detach", &branch_point]);
    dir
}

#[test]
fn a_main_that_burned_down_since_the_branch_point_does_not_fail_the_growth_check() {
    let dir = checkout_behind_a_burned_down_main();
    let output = alloc_lint(dir.path(), &[]);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn a_missing_origin_main_does_not_fail_the_growth_check() {
    let dir = checkout_behind_a_burned_down_main();
    git(
        dir.path(),
        &["update-ref", "-d", "refs/remotes/origin/main"],
    );
    let output = alloc_lint(dir.path(), &[]);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn a_git_that_cannot_start_fails_the_growth_check_with_its_os_error() {
    let dir = checkout_behind_a_burned_down_main();
    let bin = tempfile::tempdir().unwrap();
    for name in ["git", "git.exe"] {
        std::fs::write(bin.path().join(name), "").unwrap();
    }
    let output = Command::new(env!("CARGO_BIN_EXE_xtask"))
        .current_dir(dir.path())
        .env("CARGO_MANIFEST_DIR", dir.path().join("xtask"))
        .env("PATH", bin.path())
        .arg("alloc-lint")
        .stdin(Stdio::null())
        .output()
        .expect("run xtask");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(!output.status.success(), "{stderr}");
    assert!(stderr.contains("could not start git"), "{stderr}");
    assert!(stderr.contains("os error"), "{stderr}");
}

#[test]
fn an_origin_main_without_a_merge_base_skips_the_growth_check_instead_of_reading_the_index() {
    let dir = checkout_behind_a_burned_down_main();
    let root = dir.path();
    let empty_tree = git(root, &["mktree"]);
    let unrelated = git(root, &["commit-tree", &empty_tree, "-m", "unrelated"]);
    git(
        root,
        &["update-ref", "refs/remotes/origin/main", &unrelated],
    );
    let allowlist = ".agents/policy/alloc-lint-allowlist.txt";
    let grown = std::fs::read_to_string(root.join(allowlist))
        .unwrap()
        .replace("# growth: #1\n", "");
    write(root, allowlist, "# entries: 0\n");
    git(root, &["add", allowlist]);
    write(root, allowlist, &grown);
    let output = alloc_lint(root, &[]);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}
