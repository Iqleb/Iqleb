use super::*;

fn held_and_unmovable(dir: &tempfile::TempDir) -> PathBuf {
    let path = dir.path().join("settings.json");
    std::fs::create_dir(&path).unwrap();
    for slot in 0..CORRUPT_COPIES {
        let suffix = match slot {
            0 => ".corrupt".to_string(),
            slot => format!(".corrupt.{slot}"),
        };
        std::fs::create_dir_all(sibling(&path, &suffix).join("full")).unwrap();
    }
    path
}

#[test]
fn a_file_that_can_be_neither_read_nor_moved_aside_is_not_a_first_run() {
    let dir = tempfile::tempdir().unwrap();
    let path = held_and_unmovable(&dir);

    assert_eq!(loaded_settings(&path), None);
    assert!(update_settings_file(&path, serde_json::json!({ "theme": "dark" })).is_err());
    assert!(path.is_dir());
}

#[test]
fn a_damaged_file_read_without_the_lock_is_not_a_first_run() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.json");
    std::fs::write(&path, b"{\"language\": ").unwrap();
    let _held = lock_settings(&path, LOCK_WAIT).unwrap();

    assert_eq!(loaded_settings(&path), None);
    assert_eq!(std::fs::read(&path).unwrap(), b"{\"language\": ");
}

#[test]
fn a_missing_file_is_a_first_run() {
    let dir = tempfile::tempdir().unwrap();

    assert_eq!(
        loaded_settings(&dir.path().join("settings.json")),
        Some(Map::new())
    );
}
