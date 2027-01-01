use super::*;
use std::path::Path;

fn lookup(set: &KnownOutputs, path: &Path) -> OutputLookup {
    set.lookup(&path.display().to_string())
}

fn recorded_file(set: &KnownOutputs, dir: &Path, name: &str) -> PathBuf {
    let file = dir.join(name);
    std::fs::write(&file, b"data").unwrap();
    set.record(file.clone());
    file
}

#[test]
fn case_variant_spelling_tracks_filesystem_case_sensitivity() {
    let dir = tempfile::tempdir().unwrap();
    let set = KnownOutputs::default();
    let file = recorded_file(&set, dir.path(), "MixedCase.parquet");

    let lower = PathBuf::from(file.as_os_str().to_string_lossy().to_lowercase());
    assert_ne!(
        lower, file,
        "spellings must differ for the test to mean anything"
    );

    let case_insensitive = std::fs::canonicalize(&lower)
        .ok()
        .zip(std::fs::canonicalize(&file).ok())
        .is_some_and(|(a, b)| a == b);
    assert_eq!(
        lookup(&set, &lower) == OutputLookup::Known,
        case_insensitive
    );
}

#[test]
fn symlink_replacement_is_not_known() {
    let dir = tempfile::tempdir().unwrap();
    let set = KnownOutputs::default();
    let recorded = recorded_file(&set, dir.path(), "real.parquet");
    assert_eq!(lookup(&set, &recorded), OutputLookup::Known);

    let elsewhere = dir.path().join("elsewhere.parquet");
    std::fs::write(&elsewhere, b"other").unwrap();
    std::fs::remove_file(&recorded).unwrap();
    if make_symlink(&elsewhere, &recorded).is_err() {
        eprintln!("skipping: symlink creation not permitted");
        return;
    }

    assert_eq!(lookup(&set, &recorded), OutputLookup::Unknown);
}

#[test]
fn deleted_after_record_is_missing() {
    let dir = tempfile::tempdir().unwrap();
    let set = KnownOutputs::default();
    let file = recorded_file(&set, dir.path(), "gone.parquet");
    assert_eq!(lookup(&set, &file), OutputLookup::Known);

    std::fs::remove_file(&file).unwrap();
    assert_eq!(lookup(&set, &file), OutputLookup::Missing);
}

#[test]
fn moved_after_record_is_missing_at_the_old_place_and_unknown_at_the_new() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("archive")).unwrap();
    let set = KnownOutputs::default();
    let file = recorded_file(&set, dir.path(), "report.parquet");
    let moved = dir.path().join("archive").join("report.parquet");
    std::fs::rename(&file, &moved).unwrap();

    assert_eq!(lookup(&set, &file), OutputLookup::Missing);
    assert_eq!(lookup(&set, &moved), OutputLookup::Unknown);
}

#[test]
fn never_recorded_missing_path_is_unknown() {
    let dir = tempfile::tempdir().unwrap();
    let set = KnownOutputs::default();
    recorded_file(&set, dir.path(), "real.parquet");

    assert_eq!(
        lookup(&set, &dir.path().join("never.parquet")),
        OutputLookup::Unknown
    );
}

#[test]
fn a_variant_spelling_of_a_missing_output_is_unknown() {
    let dir = tempfile::tempdir().unwrap();
    let set = KnownOutputs::default();
    let file = recorded_file(&set, dir.path(), "gone.parquet");
    std::fs::remove_file(&file).unwrap();

    let dotted = format!(
        "{}{}.{}gone.parquet",
        dir.path().display(),
        std::path::MAIN_SEPARATOR,
        std::path::MAIN_SEPARATOR
    );
    assert_eq!(set.lookup(&dotted), OutputLookup::Unknown);
    assert_eq!(set.lookup(""), OutputLookup::Unknown);
}

#[test]
fn recorded_spelling_replaced_by_a_dangling_symlink_is_missing() {
    let dir = tempfile::tempdir().unwrap();
    let set = KnownOutputs::default();
    let file = recorded_file(&set, dir.path(), "link.parquet");
    std::fs::remove_file(&file).unwrap();
    if make_symlink(&dir.path().join("nowhere.parquet"), &file).is_err() {
        eprintln!("skipping: symlink creation not permitted");
        return;
    }

    assert_eq!(lookup(&set, &file), OutputLookup::Missing);
}

#[cfg(windows)]
fn make_symlink(target: &Path, link: &Path) -> std::io::Result<()> {
    std::os::windows::fs::symlink_file(target, link)
}

#[cfg(not(windows))]
fn make_symlink(target: &Path, link: &Path) -> std::io::Result<()> {
    std::os::unix::fs::symlink(target, link)
}
