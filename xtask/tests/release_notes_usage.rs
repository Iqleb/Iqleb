use std::process::{Command, Stdio};

#[test]
fn top_level_usage_lists_every_flag_release_notes_parses() {
    let output = Command::new(env!("CARGO_BIN_EXE_xtask"))
        .arg("--help")
        .stdin(Stdio::null())
        .output()
        .expect("run xtask");
    let usage = String::from_utf8_lossy(&output.stdout);
    let source = include_str!("../src/release_notes.rs");
    let flags: Vec<&str> = source
        .lines()
        .filter_map(|line| line.trim().strip_prefix('"')?.split_once("\" =>"))
        .map(|(flag, _)| flag)
        .filter(|flag| flag.starts_with("--"))
        .collect();

    let synopsis = usage
        .split("cargo xtask release-notes")
        .nth(1)
        .and_then(|rest| rest.split("cargo xtask").next())
        .expect("release-notes synopsis");
    let described = usage
        .split("release-notes flags:")
        .nth(1)
        .and_then(|rest| rest.split("\n\n").next())
        .expect("release-notes flags block");

    assert!(flags.len() >= 7, "{flags:?}");
    for flag in flags {
        assert!(synopsis.contains(flag), "{flag} missing from synopsis");
        assert!(described.contains(flag), "{flag} missing from flags block");
    }
}
