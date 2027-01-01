use std::process::{Command, Stdio};

#[test]
fn committed_notices_match_the_locked_graph() {
    let output = Command::new(env!("CARGO_BIN_EXE_xtask"))
        .args(["gen-third-party-notices", "--check"])
        .env("CARGO_MANIFEST_DIR", env!("CARGO_MANIFEST_DIR"))
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}
