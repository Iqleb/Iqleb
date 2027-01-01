use std::path::Path;

use super::*;
use crate::test_support::allow_writing;

fn known(folder: &Path) -> KnownFolders {
    let known = KnownFolders::default();
    known.record(folder);
    known
}

fn into(folder: &Path) -> Option<SavingArgs> {
    serde_json::from_value(serde_json::json!({ "folder": folder.display().to_string() })).ok()
}

fn plan_into(folder: &Path, input: &Path) -> Result<Vec<PlannedOutput>, AppError> {
    plan(
        &known(folder),
        vec![input.display().to_string()],
        OutputFormat::Parquet,
        PlanMode::Files,
        into(folder),
    )
}

fn input() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("notes.csv");
    std::fs::write(&input, "value\n777\n").unwrap();
    (dir, input)
}

fn entries(dir: &Path) -> usize {
    std::fs::read_dir(dir).unwrap().count()
}

#[test]
fn a_read_only_folder_is_refused_by_the_plan_and_left_empty() {
    let (_from, input) = input();
    let dir = tempfile::tempdir().unwrap();
    let locked = dir.path().join("locked");
    std::fs::create_dir(&locked).unwrap();
    allow_writing(&locked, false);
    let probe = locked.join("probe");
    if std::fs::write(&probe, b"").is_ok() {
        std::fs::remove_file(&probe).unwrap();
        allow_writing(&locked, true);
        eprintln!("skipping: this process can write to a folder that denies it, as root with DAC override can");
        return;
    }
    let refused = plan_into(&locked, &input);
    allow_writing(&locked, true);
    assert_eq!(
        refused.expect_err("refused").kind,
        "output-folder-read-only"
    );
    assert_eq!(entries(&locked), 0);
}

#[cfg(target_os = "linux")]
#[test]
fn a_folder_that_takes_no_new_file_is_refused_by_the_plan() {
    let (_from, input) = input();
    let sysfs = Path::new("/sys");
    if !sysfs.is_dir() || std::fs::write(sysfs.join("iqleb-probe"), b"").is_ok() {
        eprintln!("skipping: /sys is missing or takes new files here");
        return;
    }
    let refused = plan_into(sysfs, &input).expect_err("refused");
    assert_eq!(refused.kind, "output-folder-read-only");
}

#[test]
fn planning_into_a_writable_folder_leaves_nothing_behind() {
    let (_from, input) = input();
    let dir = tempfile::tempdir().unwrap();
    let planned = plan_into(dir.path(), &input).unwrap();
    assert_eq!(planned.len(), 1);
    assert_eq!(entries(dir.path()), 0);
}
