use std::path::Path;

use serde_json::Value;

const PERMISSIONS: [&str; 12] = [
    "core:default",
    "core:event:default",
    "core:window:default",
    "core:window:allow-set-theme",
    "core:window:allow-set-background-color",
    "core:window:allow-start-dragging",
    "core:window:allow-minimize",
    "core:window:allow-toggle-maximize",
    "core:window:allow-close",
    "core:window:allow-set-title",
    "core:webview:default",
    "dialog:allow-open",
];
const FORBIDDEN_PERMISSIONS: [&str; 4] = ["opener:", "shell:", "http:", "updater:"];
const FORBIDDEN_PLUGINS: [&str; 3] = [
    "tauri-plugin-shell",
    "tauri-plugin-http",
    "tauri-plugin-updater",
];

fn manifest_file(relative: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(relative);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()))
}

fn json(relative: &str) -> Value {
    serde_json::from_str(&manifest_file(relative)).unwrap()
}

fn permission_name(permission: &Value) -> &str {
    permission
        .as_str()
        .or_else(|| permission["identifier"].as_str())
        .expect("a permission is a name or has an identifier")
}

#[test]
fn the_only_capability_file_is_the_default_one() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("capabilities");
    let names: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, ["default.json"]);
}

#[test]
fn the_main_window_has_exactly_the_pinned_permissions() {
    let capability = json("capabilities/default.json");
    assert_eq!(capability["windows"], serde_json::json!(["main"]));
    let granted: Vec<&str> = capability["permissions"]
        .as_array()
        .unwrap()
        .iter()
        .map(permission_name)
        .collect();
    assert_eq!(granted, PERMISSIONS);
}

#[test]
fn no_opener_shell_http_or_updater_permission_is_granted() {
    let capability = json("capabilities/default.json");
    for permission in capability["permissions"].as_array().unwrap() {
        let name = permission_name(permission);
        for forbidden in FORBIDDEN_PERMISSIONS {
            assert!(!name.starts_with(forbidden), "{name} is granted");
        }
    }
    for pinned in PERMISSIONS {
        for forbidden in FORBIDDEN_PERMISSIONS {
            assert!(!pinned.starts_with(forbidden), "{pinned} is pinned");
        }
    }
}

#[test]
fn no_shell_http_or_updater_plugin_is_a_dependency() {
    let manifest = manifest_file("Cargo.toml");
    for plugin in FORBIDDEN_PLUGINS {
        assert!(!manifest.contains(plugin), "{plugin} is in Cargo.toml");
    }
}
