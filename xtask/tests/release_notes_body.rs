use std::process::{Command, Stdio};

#[test]
fn the_body_of_the_next_release_counts_the_changes_and_fits_the_github_limit() {
    let tmp = tempfile::tempdir().unwrap();
    let notes = tmp.path().join("iqleb-changes.md");
    let body = tmp.path().join("body.md");
    let output = Command::new(env!("CARGO_BIN_EXE_xtask"))
        .env("CARGO_MANIFEST_DIR", env!("CARGO_MANIFEST_DIR"))
        .args(["release-notes", "--version", "1.2.3", "--out"])
        .arg(&notes)
        .arg("--body")
        .arg(&body)
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );

    let notes = std::fs::read_to_string(&notes).unwrap();
    let entries = notes.lines().filter(|line| line.starts_with("- ")).count();
    let body = std::fs::read_to_string(&body).unwrap();
    assert!(body.starts_with("Iqleb 1.2.3"), "{body}");
    assert!(body.contains("iqleb-changes.md"), "{body}");
    assert!(body.contains("sha256sum -c SHA256SUMS"), "{body}");
    assert!(body.chars().count() < 5_000);
    let counted: usize = body
        .lines()
        .filter_map(|line| {
            line.strip_prefix("- ")?
                .rsplit_once(": ")?
                .1
                .parse::<usize>()
                .ok()
        })
        .sum();
    assert_eq!(counted, entries);
}

#[test]
fn the_body_of_a_release_without_macos_promises_no_macos_files() {
    let tmp = tempfile::tempdir().unwrap();
    let body = tmp.path().join("body.md");
    let output = Command::new(env!("CARGO_BIN_EXE_xtask"))
        .env("CARGO_MANIFEST_DIR", env!("CARGO_MANIFEST_DIR"))
        .args(["release-notes", "--version", "1.2.3", "--without-macos"])
        .arg("--body")
        .arg(&body)
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let body = std::fs::read_to_string(&body).unwrap();
    assert!(
        body.starts_with(
            "Iqleb 1.2.3 for Windows x64 and Linux x64. This release has no macOS files.\n"
        ),
        "{body}"
    );
    assert!(!body.contains("notarized"), "{body}");
}

fn body_of(flags: &[&str]) -> String {
    let tmp = tempfile::tempdir().unwrap();
    let body = tmp.path().join("body.md");
    let output = Command::new(env!("CARGO_BIN_EXE_xtask"))
        .env("CARGO_MANIFEST_DIR", env!("CARGO_MANIFEST_DIR"))
        .args(["release-notes", "--version", "1.2.3", "--body"])
        .arg(&body)
        .args(flags)
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    std::fs::read_to_string(&body).unwrap()
}

#[test]
fn the_body_claims_no_windows_signature_unless_told_the_files_are_signed() {
    let body = body_of(&[]);
    assert!(body.contains("The Windows files are not signed."), "{body}");
    assert!(!body.contains("Authenticode"), "{body}");
    assert!(body.contains("notarized by Apple"), "{body}");
}

#[test]
fn the_body_of_a_signed_windows_release_says_authenticode() {
    let body = body_of(&["--signed-windows"]);
    assert!(
        body.contains("The Windows files are Authenticode-signed."),
        "{body}"
    );
    assert!(!body.contains("not signed"), "{body}");
}
