use std::ffi::OsString;

use super::*;

#[test]
fn an_absolute_existing_folder_overrides_the_settings_folder() {
    let dir = tempfile::tempdir().unwrap();
    assert!(dir.path().is_absolute());
    assert_eq!(
        config_dir_override(Some(dir.path().as_os_str().to_owned())),
        Some(dir.path().to_path_buf())
    );
}

#[test]
fn an_unset_or_empty_value_keeps_the_default_folder() {
    assert_eq!(config_dir_override(None), None);
    assert_eq!(config_dir_override(Some(OsString::new())), None);
}

#[test]
fn a_relative_folder_keeps_the_default_folder() {
    assert!(Path::new("src").is_dir());
    assert_eq!(config_dir_override(Some(OsString::from("src"))), None);
    assert_eq!(config_dir_override(Some(OsString::from("."))), None);
}

#[test]
fn a_missing_folder_or_a_file_keeps_the_default_folder() {
    let dir = tempfile::tempdir().unwrap();
    let missing = dir.path().join("gone");
    assert_eq!(config_dir_override(Some(missing.into_os_string())), None);

    let file = dir.path().join("settings.json");
    std::fs::write(&file, "{}").unwrap();
    assert_eq!(config_dir_override(Some(file.into_os_string())), None);
}

#[test]
fn the_variable_is_named_iqleb_config_dir() {
    assert_eq!(CONFIG_DIR_ENV, "IQLEB_CONFIG_DIR");
}
