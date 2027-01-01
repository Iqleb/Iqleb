use super::*;

fn settings_in(dir: &tempfile::TempDir, bytes: &[u8]) -> PathBuf {
    let path = dir.path().join("settings.json");
    std::fs::write(&path, bytes).unwrap();
    path
}

fn kept_field(settings: &Map<String, Value>) -> Option<&str> {
    settings
        .get(SETTINGS_KEPT_ASIDE_FIELD)
        .and_then(Value::as_str)
}

#[test]
fn the_first_load_after_a_file_is_kept_aside_names_the_kept_copy() {
    let dir = tempfile::tempdir().unwrap();
    let path = settings_in(&dir, b"{\"language\": ");

    let settings = loaded_settings(&path).unwrap();

    let kept = dir.path().join("settings.json.corrupt");
    assert_eq!(kept_field(&settings), Some(kept.to_str().unwrap()));
    assert_eq!(settings.len(), 1);
}

#[test]
fn a_kept_copy_made_before_the_first_load_is_still_reported_once() {
    let dir = tempfile::tempdir().unwrap();
    let path = settings_in(&dir, b"[1, 2]");

    assert!(read_settings_file(&path).is_empty());
    update_settings_file(&path, serde_json::json!({ "theme": "dark" })).unwrap();

    let first = loaded_settings(&path).unwrap();
    let kept = dir.path().join("settings.json.corrupt");
    assert_eq!(kept_field(&first), Some(kept.to_str().unwrap()));
    assert_eq!(first.get("theme"), Some(&Value::from("dark")));

    let second = loaded_settings(&path).unwrap();
    assert_eq!(kept_field(&second), None);
    assert_eq!(second.get("theme"), Some(&Value::from("dark")));
}

#[test]
fn a_clean_first_run_and_a_valid_file_report_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.json");
    assert_eq!(kept_field(&loaded_settings(&path).unwrap()), None);

    std::fs::write(&path, b"{\"theme\": \"light\"}").unwrap();
    let settings = loaded_settings(&path).unwrap();
    assert_eq!(kept_field(&settings), None);
    assert_eq!(settings.get("theme"), Some(&Value::from("light")));
}

#[test]
fn a_saved_field_with_the_reserved_name_is_never_reported() {
    let dir = tempfile::tempdir().unwrap();
    let path = settings_in(
        &dir,
        b"{\"settingsKeptAside\": \"/elsewhere\", \"theme\": \"dark\"}",
    );

    let settings = loaded_settings(&path).unwrap();

    assert_eq!(kept_field(&settings), None);
    assert_eq!(settings.get("theme"), Some(&Value::from("dark")));
}
