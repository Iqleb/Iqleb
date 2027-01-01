use std::process::{Command, Stdio};

#[test]
fn an_empty_path_prints_skip_lines_and_a_final_skipped_line_and_exits_zero() {
    let empty = tempfile::tempdir().unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_xtask"))
        .arg("independent-readers")
        .env("PATH", empty.path())
        .stdin(Stdio::null())
        .output()
        .expect("run xtask");
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(output.status.success(), "{stdout}");
    assert!(stdout.contains("SKIP soffice: not installed"), "{stdout}");
    assert!(stdout.contains("SKIP pandoc: not installed"), "{stdout}");
    assert!(stdout.contains("SKIP pdftoppm: not installed"), "{stdout}");
    let last = stdout.lines().last().unwrap();
    assert!(last.starts_with("SKIPPED"), "{stdout}");
    assert!(!stdout.contains("PASS"), "{stdout}");
}
