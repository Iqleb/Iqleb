use std::path::Path;

use serde_json::Value;

fn windows(file: &str) -> Vec<Value> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(file);
    let conf: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    conf["app"]["windows"].as_array().unwrap().clone()
}

#[test]
fn the_window_keeps_its_minimum_size() {
    let windows = windows("tauri.conf.json");
    assert_eq!(windows.len(), 1);
    assert_eq!(windows[0]["minWidth"], 560);
    assert_eq!(windows[0]["minHeight"], 480);
}

#[test]
fn the_window_draws_its_own_frame_except_on_macos() {
    let base = windows("tauri.conf.json");
    assert_eq!(base[0]["decorations"], false);
    let mut native = base.clone();
    native[0]["decorations"] = Value::Bool(true);
    assert_eq!(windows("tauri.macos.conf.json"), native);
}
