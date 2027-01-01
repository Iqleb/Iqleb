use super::*;

#[test]
fn run_writes_the_assembled_section_to_out() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("changes");
    std::fs::create_dir(&dir).unwrap();
    write(&dir, "README.md", "# Not a fragment\n");
    write(&dir, "mnt-4.md", "Category: Added\n\nA changelog.\n");
    write(
        &dir,
        "sec-1.md",
        "Category: Security\n\nA decompression guard.\n",
    );
    let out = tmp.path().join("nested/notes.md");

    run(&[
        "--dir".to_string(),
        dir.to_str().unwrap().to_string(),
        "--out".to_string(),
        out.to_str().unwrap().to_string(),
        "--version".to_string(),
        "0.2.0".to_string(),
        "--date".to_string(),
        "2026-07-26".to_string(),
    ])
    .unwrap();

    assert_eq!(
        std::fs::read_to_string(&out).unwrap(),
        "## [0.2.0] - 2026-07-26\n\
         \n\
         ### Added\n\
         \n\
         - A changelog. (MNT-4)\n\
         \n\
         ### Security\n\
         \n\
         - A decompression guard. (SEC-1)\n"
    );
}

#[test]
fn run_rejects_unknown_flags_dangling_values_and_bad_dates() {
    assert!(run(&["--bogus".to_string()])
        .unwrap_err()
        .contains("--bogus"));
    assert!(run(&["--version".to_string()])
        .unwrap_err()
        .contains("--version needs a value"));
    assert!(run(&["--date".to_string(), "yesterday".to_string()])
        .unwrap_err()
        .contains("YYYY-MM-DD"));
}

#[test]
fn the_tag_build_publishes_the_section_the_release_commit_folded() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("changes");
    std::fs::create_dir(&dir).unwrap();
    write(&dir, "README.md", "# Not a fragment\n");
    write(&dir, "issue-7.md", "Category: Fixed\n\nA fix.\n");
    let changelog = tmp.path().join("CHANGELOG.md");
    std::fs::write(&changelog, "# Changelog\n\n## [Unreleased]\n").unwrap();
    let notes = tmp.path().join("notes.md");
    let args = |extra: &[&str]| -> Vec<String> {
        [
            "--dir",
            dir.to_str().unwrap(),
            "--changelog",
            changelog.to_str().unwrap(),
            "--version",
            "0.2.0",
        ]
        .iter()
        .chain(extra)
        .map(|arg| arg.to_string())
        .collect()
    };

    run(&args(&["--date", "2026-10-01", "--write"])).unwrap();
    std::fs::remove_file(dir.join("issue-7.md")).unwrap();
    run(&args(&[
        "--from-changelog",
        "--out",
        notes.to_str().unwrap(),
    ]))
    .unwrap();

    assert_eq!(
        std::fs::read_to_string(&notes).unwrap(),
        "## [0.2.0] - 2026-10-01\n\n### Fixed\n\n- A fix. (ISSUE-7)\n"
    );
}

#[test]
fn from_changelog_refuses_a_fragment_left_unfolded() {
    let tmp = tempfile::tempdir().unwrap();
    write(
        tmp.path(),
        "issue-9.md",
        "Category: Added\n\nA late change.\n",
    );
    let err = run(&[
        "--from-changelog".to_string(),
        "--dir".to_string(),
        tmp.path().to_str().unwrap().to_string(),
        "--changelog".to_string(),
        tmp.path()
            .join("CHANGELOG.md")
            .to_str()
            .unwrap()
            .to_string(),
    ])
    .unwrap_err();
    assert!(err.contains("ISSUE-9"), "{err}");
}

#[test]
fn write_and_from_changelog_cannot_be_combined() {
    let tmp = tempfile::tempdir().unwrap();
    let err = run(&[
        "--write".to_string(),
        "--from-changelog".to_string(),
        "--changelog".to_string(),
        tmp.path()
            .join("CHANGELOG.md")
            .to_str()
            .unwrap()
            .to_string(),
    ])
    .unwrap_err();
    assert!(err.contains("cannot be combined"), "{err}");
}

#[test]
fn the_repos_own_fragments_are_well_formed() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/changes");
    let fragments = read_fragments(&dir).unwrap();
    let section = render_section(&fragments, "0.0.0-test", "2026-01-01");
    assert!(
        section.starts_with("## [0.0.0-test] - 2026-01-01\n"),
        "{section}"
    );
}
