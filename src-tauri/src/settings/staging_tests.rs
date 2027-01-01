use super::*;
use crate::test_support::file_names;

#[test]
fn a_stale_staging_file_is_gone_after_the_next_save() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.json");
    for pid in [1, 4242, 4_194_304] {
        std::fs::write(dir.path().join(format!("settings.json.{pid}.tmp")), b"{").unwrap();
    }

    update_settings_file(&path, serde_json::json!({ "language": "ar" })).unwrap();

    assert_eq!(
        file_names(dir.path()),
        ["settings.json", "settings.json.lock"]
    );
}

#[test]
fn only_names_of_the_staging_pattern_are_removed() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.json");
    let keep = [
        "settings.json.tmp",
        "settings.json..tmp",
        "settings.json.abc.tmp",
        "settings.json.12.tmp.bak",
        "settings.json.12.TMP",
        "xsettings.json.12.tmp",
        "other.json.12.tmp",
        "settings.json.corrupt",
        "settings.json.corrupt.1",
        "settings.json.lock",
        "notes.tmp",
    ];
    for name in keep {
        std::fs::write(dir.path().join(name), b"x").unwrap();
    }
    std::fs::create_dir(dir.path().join("settings.json.99.tmp")).unwrap();
    std::fs::write(dir.path().join("settings.json.99.tmp").join("inner"), b"x").unwrap();

    update_settings_file(&path, serde_json::json!({ "language": "ar" })).unwrap();

    let mut expected: Vec<_> = keep.iter().map(|name| name.to_string()).collect();
    expected.extend([
        "settings.json".to_string(),
        "settings.json.99.tmp".to_string(),
    ]);
    expected.sort();
    expected.dedup();
    assert_eq!(file_names(dir.path()), expected);
    assert!(dir
        .path()
        .join("settings.json.99.tmp")
        .join("inner")
        .exists());
}
