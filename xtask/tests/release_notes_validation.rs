use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use crate::common::stderr;

struct Workspace {
    _tmp: tempfile::TempDir,
    dir: PathBuf,
    changelog: PathBuf,
}

fn workspace(changelog: &str) -> Workspace {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("frag");
    std::fs::create_dir(&dir).unwrap();
    std::fs::write(dir.join("issue-1.md"), "Category: Added\n\nOne.\n").unwrap();
    let changelog_path = tmp.path().join("CHANGELOG.md");
    std::fs::write(&changelog_path, changelog).unwrap();
    Workspace {
        _tmp: tmp,
        dir,
        changelog: changelog_path,
    }
}

fn release_notes(ws: &Workspace, extra: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_xtask"))
        .env("CARGO_MANIFEST_DIR", env!("CARGO_MANIFEST_DIR"))
        .arg("release-notes")
        .arg("--dir")
        .arg(&ws.dir)
        .arg("--changelog")
        .arg(&ws.changelog)
        .args(extra)
        .stdin(Stdio::null())
        .output()
        .unwrap()
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap()
}

fn heading_count(text: &str, version: &str) -> usize {
    let heading = format!("## [{version}]");
    text.lines()
        .filter(|line| line.starts_with(&heading))
        .count()
}

const EMPTY: &str = "# Changelog\n\n## [Unreleased]\n\n";

#[test]
fn a_second_write_for_the_same_version_is_refused_and_leaves_the_changelog_alone() {
    let ws = workspace(EMPTY);
    let write = ["--version", "1.2.3", "--date", "2026-01-01", "--write"];
    let first = release_notes(&ws, &write);
    assert_eq!(first.status.code(), Some(0), "{}", stderr(&first));
    let after_first = read(&ws.changelog);

    let second = release_notes(&ws, &write);
    assert_eq!(second.status.code(), Some(1));
    let message = stderr(&second);
    assert!(message.contains("1.2.3"), "{message}");
    assert!(message.contains("CHANGELOG.md"), "{message}");
    assert_eq!(read(&ws.changelog), after_first);
    assert_eq!(heading_count(&after_first, "1.2.3"), 1);
}

#[test]
fn a_heading_without_a_date_suffix_also_blocks_the_write() {
    let before = "# Changelog\n\n## [Unreleased]\n\n## [1.2.3]\n\n- Old.\n";
    let ws = workspace(before);
    let output = release_notes(&ws, &["--version", "1.2.3", "--write"]);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(read(&ws.changelog), before);
}

#[test]
fn a_different_version_or_a_longer_version_sharing_a_prefix_is_not_a_duplicate() {
    let before = "# Changelog\n\n## [Unreleased]\n\n## [1.2.30] - 2026-01-01\n\n- Old.\n";
    let ws = workspace(before);
    for version in ["1.2.3", "1.2.4"] {
        let output = release_notes(&ws, &["--version", version, "--write"]);
        assert_eq!(
            output.status.code(),
            Some(0),
            "{version}: {}",
            stderr(&output)
        );
        assert_eq!(heading_count(&read(&ws.changelog), version), 1);
    }
}

#[test]
fn a_refused_write_does_not_touch_the_out_file_either() {
    let ws = workspace("# Changelog\n\n## [Unreleased]\n\n## [1.2.3] - 2026-01-01\n");
    let out = ws.dir.parent().unwrap().join("notes.md");
    let output = release_notes(
        &ws,
        &[
            "--version",
            "1.2.3",
            "--write",
            "--out",
            out.to_str().unwrap(),
        ],
    );
    assert_eq!(output.status.code(), Some(1));
    assert!(!out.exists());
}

#[test]
fn from_changelog_still_reads_an_existing_section_for_the_version() {
    let ws = workspace("# Changelog\n\n## [Unreleased]\n\n## [1.2.3] - 2026-01-01\n\n- Old.\n");
    std::fs::remove_file(ws.dir.join("issue-1.md")).unwrap();
    let output = release_notes(&ws, &["--version", "1.2.3", "--from-changelog"]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert!(String::from_utf8_lossy(&output.stdout).contains("## [1.2.3] - 2026-01-01"));
}

#[test]
fn dates_must_be_real_calendar_dates() {
    let ws = workspace(EMPTY);
    for date in [
        "2024-02-29",
        "2000-02-29",
        "2026-12-31",
        "2026-01-01",
        "2026-04-30",
    ] {
        let output = release_notes(&ws, &["--version", "1.2.3", "--date", date]);
        assert_eq!(output.status.code(), Some(0), "{date}: {}", stderr(&output));
        assert!(
            String::from_utf8_lossy(&output.stdout).starts_with(&format!("## [1.2.3] - {date}\n"))
        );
    }
    for date in [
        "2023-02-29",
        "1900-02-29",
        "2026-02-30",
        "2026-13-45",
        "2026-00-10",
        "2026-04-31",
        "2026-06-31",
        "2026-09-31",
        "2026-11-31",
        "2026-01-00",
        "2026-01-32",
    ] {
        let output = release_notes(&ws, &["--version", "1.2.3", "--date", date]);
        assert_eq!(output.status.code(), Some(2), "{date}");
        let message = stderr(&output);
        assert!(message.contains(date), "{message}");
        assert!(
            message.contains("usage: cargo xtask release-notes"),
            "{message}"
        );
        assert!(output.stdout.is_empty(), "{date}");
    }
}

#[test]
fn versions_must_be_numeric_x_y_z() {
    let ws = workspace(EMPTY);
    for version in [
        "0.1.0",
        "1.2.3",
        "10.20.30",
        "0.2.0-rc.1",
        "1.0.0-beta.2",
        "1.0.0-0",
        "1.0.0-x-y.7",
    ] {
        let output = release_notes(&ws, &["--version", version, "--date", "2026-01-01"]);
        assert_eq!(
            output.status.code(),
            Some(0),
            "{version}: {}",
            stderr(&output)
        );
    }
    for version in [
        "v-banana",
        "1.2",
        "1",
        "1.2.3.4",
        "v1.2.3",
        "1.2.x",
        "",
        "1..3",
        "01.2.3",
        "1.0.0-",
        "1.0.0-rc..1",
        "1.0.0-rc.01",
        "1.0.0-rc_1",
        "1.0.0+build",
        "1.0.0-rc.1+build",
        "-1.2.3",
        " 1.2.3",
    ] {
        let output = release_notes(&ws, &["--version", version, "--date", "2026-01-01"]);
        assert_eq!(output.status.code(), Some(2), "{version:?}");
        let message = stderr(&output);
        assert!(message.contains("--version"), "{message}");
        assert!(
            message.contains("usage: cargo xtask release-notes"),
            "{message}"
        );
        assert!(output.stdout.is_empty(), "{version:?}");
    }
}

#[test]
fn an_invalid_version_is_refused_before_a_write_touches_the_changelog() {
    let ws = workspace(EMPTY);
    let output = release_notes(&ws, &["--version", "v-banana", "--write"]);
    assert_eq!(output.status.code(), Some(2));
    assert_eq!(read(&ws.changelog), EMPTY);
}

#[test]
fn the_default_version_is_the_workspace_version_and_unknown_flags_are_usage_errors() {
    let ws = workspace(EMPTY);
    let output = release_notes(&ws, &["--date", "2026-01-01"]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let expected = format!("## [{}] - 2026-01-01\n", env!("CARGO_PKG_VERSION"));
    assert!(String::from_utf8_lossy(&output.stdout).starts_with(&expected));

    let output = release_notes(&ws, &["--bogus"]);
    assert_eq!(output.status.code(), Some(2));
}

#[test]
fn a_prerelease_version_is_written_once_and_a_repeat_is_refused() {
    let ws = workspace(EMPTY);
    let write = ["--version", "0.2.0-rc.1", "--date", "2026-01-01", "--write"];
    let first = release_notes(&ws, &write);
    assert_eq!(first.status.code(), Some(0), "{}", stderr(&first));
    let after_first = read(&ws.changelog);
    assert_eq!(heading_count(&after_first, "0.2.0-rc.1"), 1);

    let second = release_notes(&ws, &write);
    assert_eq!(second.status.code(), Some(1));
    assert!(stderr(&second).contains("0.2.0-rc.1"));
    assert_eq!(read(&ws.changelog), after_first);

    let release = release_notes(&ws, &["--version", "0.2.0", "--write"]);
    assert_eq!(release.status.code(), Some(0), "{}", stderr(&release));
}
