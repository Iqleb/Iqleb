use std::process::{Command, Stdio};

#[test]
fn merge_check_usage_lists_every_accepted_option() {
    let output = Command::new(env!("CARGO_BIN_EXE_xtask"))
        .args(["merge-check", "--help"])
        .stdin(Stdio::null())
        .output()
        .expect("run xtask");
    let stdout = String::from_utf8_lossy(&output.stdout);

    assert!(output.status.success());
    for line in [
        "usage: cargo xtask merge-check [<pr-ref>] [--base <branch>] [--tests]\n           [--pr-body <file>]\n",
        "usage: cargo xtask merge-check --batch <pr-head-sha>... [--base <branch>]\n           [--tests | --full] [--bisect] [--pr-body <file>]...\n",
        "usage: cargo xtask merge-check --expect-tree <tree-sha> [--base <branch>]\n",
    ] {
        assert!(stdout.contains(line), "missing {line:?} in {stdout}");
    }
}
