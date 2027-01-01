use std::process::{Command, Stdio};

#[test]
fn a_library_fragment_is_folded_into_the_changelog_under_its_own_heading() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("frag");
    std::fs::create_dir(&dir).unwrap();
    std::fs::write(dir.join("issue-1.md"), "Category: Fixed\n\nA crash.\n").unwrap();
    std::fs::write(
        dir.join("issue-1-library.md"),
        "Library: Removed\n\n`open_au` is no longer public.\n",
    )
    .unwrap();
    let changelog = tmp.path().join("CHANGELOG.md");
    std::fs::write(&changelog, "# Changelog\n\n## [Unreleased]\n\n").unwrap();

    let release_notes = |extra: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_xtask"))
            .env("CARGO_MANIFEST_DIR", env!("CARGO_MANIFEST_DIR"))
            .arg("release-notes")
            .arg("--dir")
            .arg(&dir)
            .arg("--changelog")
            .arg(&changelog)
            .args(["--version", "1.2.3", "--date", "2026-01-01"])
            .args(extra)
            .stdin(Stdio::null())
            .output()
            .unwrap()
    };
    let section = "## [1.2.3] - 2026-01-01\n\
                   \n\
                   ### Fixed\n\
                   \n\
                   - A crash. (ISSUE-1)\n\
                   \n\
                   ### Library (preview)\n\
                   \n\
                   - Removed: `open_au` is no longer public. (ISSUE-1-LIBRARY)\n";

    let written = release_notes(&["--write"]);
    assert_eq!(
        written.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&written.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&written.stdout), section);

    std::fs::remove_file(dir.join("issue-1.md")).unwrap();
    std::fs::remove_file(dir.join("issue-1-library.md")).unwrap();
    let published = release_notes(&["--from-changelog"]);
    assert_eq!(published.status.code(), Some(0));
    assert_eq!(String::from_utf8_lossy(&published.stdout), section);
}

#[test]
fn a_library_fragment_with_an_unknown_category_fails_the_command() {
    let tmp = tempfile::tempdir().unwrap();
    std::fs::write(
        tmp.path().join("issue-1.md"),
        "Library: Breaking\n\nA path.\n",
    )
    .unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_xtask"))
        .env("CARGO_MANIFEST_DIR", env!("CARGO_MANIFEST_DIR"))
        .arg("release-notes")
        .arg("--dir")
        .arg(tmp.path())
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    let message = String::from_utf8_lossy(&output.stderr);
    assert!(message.contains("issue-1.md"), "{message}");
    assert!(message.contains("'Breaking'"), "{message}");
    assert!(output.stdout.is_empty());
}
