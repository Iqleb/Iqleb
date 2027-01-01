use super::*;

fn assert_names_the_file(error: &AppError, path: &Path) {
    assert_eq!(error.kind, "app-file-failed");
    assert_eq!(error.fields["path"], path.display().to_string());
    assert_eq!(error.fields["detail"], error.message);
    assert_eq!(error.fields["detailTag"], "foreign");
}

#[test]
fn a_file_another_window_holds_is_named_as_busy_not_as_an_internal_fault() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("history.json");
    let _held = lock_settings(&path, LOCK_WAIT).unwrap();

    let error = lock_settings(&path, Duration::from_millis(20))
        .err()
        .unwrap();

    assert_eq!(error.kind, "app-file-locked");
    assert_eq!(error.fields["file"], "history.json");
}

#[test]
fn a_file_that_cannot_be_written_names_its_path_and_the_reason() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.json");
    std::fs::create_dir(sibling(&path, &format!(".{}.tmp", std::process::id()))).unwrap();

    assert_names_the_file(&write_atomic(&path, b"{}").unwrap_err(), &path);
}

#[test]
fn a_folder_that_cannot_be_made_names_the_file_it_was_for() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("Iqleb"), b"").unwrap();
    let path = dir.path().join("Iqleb").join("settings.json");

    assert_names_the_file(&lock_settings(&path, LOCK_WAIT).err().unwrap(), &path);
}
