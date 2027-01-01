use super::*;

fn loaded(bytes: &[u8]) -> (tempfile::TempDir, Map<String, Value>) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.json");
    std::fs::write(&path, bytes).unwrap();
    let settings = loaded_settings(&path).unwrap();
    (dir, settings)
}

fn kept_aside(dir: &tempfile::TempDir) -> bool {
    dir.path().join("settings.json.corrupt").exists()
}

#[test]
fn a_file_without_the_two_widths_loads() {
    let (dir, settings) = loaded(br#"{"language": "ar"}"#);

    assert_eq!(settings.get("language"), Some(&Value::from("ar")));
    assert!(!settings.contains_key(LIST_WIDTH.field));
    assert!(!settings.contains_key(PANEL_WIDTH.field));
    assert!(!kept_aside(&dir));
}

#[test]
fn a_file_with_out_of_range_widths_loads_whole() {
    let (dir, settings) = loaded(br#"{"language": "ar", "listWidth": 20, "panelWidth": 9999}"#);

    assert_eq!(settings.get("language"), Some(&Value::from("ar")));
    assert_eq!(settings.get(LIST_WIDTH.field), Some(&Value::from(20)));
    assert_eq!(settings.get(PANEL_WIDTH.field), Some(&Value::from(9999)));
    assert!(!settings.contains_key(SETTINGS_KEPT_ASIDE_FIELD));
    assert!(!kept_aside(&dir));
}

#[test]
fn a_file_with_a_width_that_is_not_a_number_loads_whole() {
    let (dir, settings) = loaded(br#"{"listWidth": "x", "panelWidth": null}"#);

    assert_eq!(settings.get(LIST_WIDTH.field), Some(&Value::from("x")));
    assert_eq!(settings.get(PANEL_WIDTH.field), Some(&Value::Null));
    assert!(!kept_aside(&dir));
}

#[test]
fn a_saved_width_is_merged_beside_the_other_settings() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.json");
    std::fs::write(&path, br#"{"language": "ar", "panelWidth": 420}"#).unwrap();

    update_settings_file(&path, serde_json::json!({ "listWidth": 300 })).unwrap();

    let settings = loaded_settings(&path).unwrap();
    assert_eq!(settings.get("language"), Some(&Value::from("ar")));
    assert_eq!(settings.get(LIST_WIDTH.field), Some(&Value::from(300)));
    assert_eq!(settings.get(PANEL_WIDTH.field), Some(&Value::from(420)));
}

#[test]
fn the_defaults_lie_inside_their_limits() {
    assert_eq!(
        (LIST_WIDTH.min, LIST_WIDTH.max, LIST_WIDTH.default),
        (160, 440, 240)
    );
    assert_eq!(
        (PANEL_WIDTH.min, PANEL_WIDTH.max, PANEL_WIDTH.default),
        (280, 600, 380)
    );
}
