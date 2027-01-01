use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use serde_json::Value;

const CONFIGS: [&str; 6] = [
    "tauri.conf.json",
    "tauri.linux.conf.json",
    "tauri.macos.conf.json",
    "tauri.windows.conf.json",
    "windows/installer.conf.json",
    "macos/bundle.conf.json",
];
const LOCAL_SOURCES: [&str; 3] = ["'self'", "ipc:", "http://ipc.localhost"];
const DEV_URL: &str = "http://localhost:1420";

fn manifest_path(relative: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join(relative)
}

fn text(relative: &str) -> String {
    let path = manifest_path(relative);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()))
}

fn bytes(relative: &str) -> Vec<u8> {
    let path = manifest_path(relative);
    std::fs::read(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()))
}

fn json(relative: &str) -> Value {
    serde_json::from_str(&text(relative)).unwrap_or_else(|e| panic!("parse {relative}: {e}"))
}

fn keys_and_strings<'a>(value: &'a Value, keys: &mut Vec<&'a str>, strings: &mut Vec<&'a str>) {
    match value {
        Value::Object(map) => {
            for (key, child) in map {
                if key != "$schema" {
                    keys.push(key);
                    keys_and_strings(child, keys, strings);
                }
            }
        }
        Value::Array(items) => {
            for item in items {
                keys_and_strings(item, keys, strings);
            }
        }
        Value::String(string) => strings.push(string),
        _ => {}
    }
}

fn csp() -> Vec<(String, Vec<String>)> {
    json("tauri.conf.json")["app"]["security"]["csp"]
        .as_str()
        .expect("the CSP is one string")
        .split(';')
        .map(str::trim)
        .filter(|directive| !directive.is_empty())
        .map(|directive| {
            let mut words = directive.split_whitespace().map(str::to_owned);
            (words.next().unwrap(), words.collect())
        })
        .collect()
}

#[test]
fn the_csp_has_exactly_the_three_pinned_directives() {
    let expected = [
        ("default-src", vec!["'self'"]),
        ("style-src", vec!["'self'"]),
        ("connect-src", LOCAL_SOURCES.to_vec()),
    ];
    let actual = csp();
    assert_eq!(actual.len(), expected.len(), "{actual:?}");
    for ((name, sources), (expected_name, expected_sources)) in actual.iter().zip(expected) {
        assert_eq!(name, expected_name);
        assert_eq!(sources, &expected_sources);
    }
}

#[test]
fn the_only_urls_in_any_config_are_the_dev_server_and_the_ipc_origin() {
    for file in CONFIGS {
        let config = json(file);
        let (mut keys, mut strings) = (Vec::new(), Vec::new());
        keys_and_strings(&config, &mut keys, &mut strings);
        for string in strings {
            for word in string.split([' ', ';']) {
                if word.contains("://") {
                    assert!(
                        word == DEV_URL || word == "http://ipc.localhost",
                        "{file} names {word}"
                    );
                }
            }
        }
    }
}

#[test]
fn no_config_loosens_the_webview_or_adds_an_updater() {
    for file in CONFIGS {
        let config = json(file);
        let (mut keys, mut strings) = (Vec::new(), Vec::new());
        keys_and_strings(&config, &mut keys, &mut strings);
        for key in keys {
            assert!(!key.starts_with("dangerous"), "{file} sets {key}");
            assert!(
                ![
                    "plugins",
                    "updater",
                    "createUpdaterArtifacts",
                    "withGlobalTauri",
                    "assetProtocol",
                    "devtools",
                    "proxyUrl",
                    "additionalBrowserArgs",
                ]
                .contains(&key),
                "{file} sets {key}"
            );
        }
    }
}

#[test]
fn no_platform_overlay_replaces_the_security_or_identity_settings() {
    for file in &CONFIGS[1..] {
        let config = json(file);
        assert!(config["app"]["security"].is_null(), "{file}");
        for key in ["identifier", "version", "productName"] {
            assert!(config[key].is_null(), "{file} replaces {key}");
        }
        for key in ["frontendDist", "devUrl"] {
            assert!(config["build"][key].is_null(), "{file} replaces {key}");
        }
    }
}

#[test]
fn the_capability_is_never_granted_to_remote_content() {
    let capability = json("capabilities/default.json");
    assert!(capability.get("remote").is_none());
    assert!(capability.get("local").is_none_or(|local| local == true));
    assert!(capability.get("webviews").is_none());
}

#[test]
fn the_dev_server_is_the_port_vite_pins() {
    let build = &json("tauri.conf.json")["build"];
    assert_eq!(build["devUrl"], DEV_URL);
    let vite = text("../vite.config.ts");
    let port = DEV_URL.rsplit(':').next().unwrap();
    assert!(vite.contains(&format!("port: {port},")));
    assert!(vite.contains("strictPort: true"));
}

#[test]
fn the_build_commands_run_scripts_the_package_defines() {
    let build = &json("tauri.conf.json")["build"];
    let package = json("../package.json");
    for key in ["beforeDevCommand", "beforeBuildCommand"] {
        let script = build[key].as_str().unwrap().strip_prefix("pnpm ").unwrap();
        assert!(package["scripts"][script].is_string(), "{key}: {script}");
    }
}

#[test]
fn the_app_version_matches_the_workspace_and_the_frontend_package() {
    let version = env!("CARGO_PKG_VERSION");
    assert_eq!(json("tauri.conf.json")["version"], version);
    assert_eq!(json("../package.json")["version"], version);
}

#[test]
fn the_identity_and_license_metadata_are_pinned() {
    let config = json("tauri.conf.json");
    assert_eq!(config["productName"], "Iqleb");
    assert_eq!(config["identifier"], "com.iqleb.desktop");
    assert_eq!(config["bundle"]["license"], env!("CARGO_PKG_LICENSE"));
    let license = config["bundle"]["licenseFile"].as_str().unwrap();
    assert!(!bytes(license).is_empty());
}

#[test]
fn the_windows_binary_name_is_the_cargo_binary() {
    let name = json("tauri.windows.conf.json")["mainBinaryName"]
        .as_str()
        .unwrap()
        .to_owned();
    assert!(text("Cargo.toml").contains(&format!("[[bin]]\nname = \"{name}\"")));
}

#[test]
fn no_config_names_the_app_binary_like_the_command_line_beside_it() {
    for file in CONFIGS {
        let config = json(file);
        let name = config["mainBinaryName"].as_str().unwrap_or_default();
        assert!(!name.eq_ignore_ascii_case("iqleb"), "{file}");
    }
}

#[test]
fn every_bundled_resource_exists() {
    let resources = &json("tauri.conf.json")["bundle"]["resources"];
    let resources = resources.as_object().unwrap();
    assert!(!resources.is_empty());
    for source in resources.keys() {
        assert!(!bytes(source).is_empty(), "{source} is empty");
    }
}

#[test]
fn every_installer_asset_has_a_checked_in_icon() {
    let resources = json("windows/installer.conf.json");
    let resources = resources["bundle"]["resources"].as_object().unwrap();
    let assets: Vec<&str> = resources
        .values()
        .filter_map(|target| target.as_str().unwrap().strip_prefix("Assets/"))
        .collect();
    assert!(!assets.is_empty());
    for asset in assets {
        assert!(!bytes(&format!("icons/{asset}")).is_empty(), "{asset}");
    }
}

fn png_size(relative: &str) -> (u32, u32) {
    let data = bytes(relative);
    assert_eq!(&data[..8], b"\x89PNG\r\n\x1a\n", "{relative}");
    assert_eq!(&data[12..16], b"IHDR", "{relative}");
    let at = |start: usize| u32::from_be_bytes(data[start..start + 4].try_into().unwrap());
    assert_eq!(data[25], 6, "{relative} is not RGBA");
    (at(16), at(20))
}

#[test]
fn every_listed_icon_is_the_format_and_size_its_name_says() {
    let config = json("tauri.conf.json");
    let listed: Vec<&str> = config["bundle"]["icon"]
        .as_array()
        .unwrap()
        .iter()
        .map(|icon| icon.as_str().unwrap())
        .collect();
    assert_eq!(
        listed,
        [
            "icons/32x32.png",
            "icons/128x128.png",
            "icons/128x128@2x.png",
            "icons/icon.icns",
            "icons/icon.ico",
            "icons/icon.png",
        ]
    );
    assert_eq!(png_size("icons/32x32.png"), (32, 32));
    assert_eq!(png_size("icons/128x128.png"), (128, 128));
    assert_eq!(png_size("icons/128x128@2x.png"), (256, 256));
    assert_eq!(png_size("icons/icon.png"), (512, 512));
    let icns = bytes("icons/icon.icns");
    assert_eq!(&icns[..4], b"icns");
    assert_eq!(
        u32::from_be_bytes(icns[4..8].try_into().unwrap()) as usize,
        icns.len()
    );
    let ico = bytes("icons/icon.ico");
    assert_eq!(&ico[..4], [0, 0, 1, 0]);
    assert!(u16::from_le_bytes([ico[4], ico[5]]) > 0);
}

#[test]
fn every_store_logo_is_the_size_its_name_says() {
    assert_eq!(png_size("icons/Square44x44Logo.png"), (44, 44));
    assert_eq!(png_size("icons/Square150x150Logo.png"), (150, 150));
    assert_eq!(png_size("icons/StoreLogo.png"), (50, 50));
}

#[test]
fn every_deb_file_comes_from_the_repository_or_the_release_build() {
    let config = json("tauri.conf.json");
    let files = config["bundle"]["linux"]["deb"]["files"]
        .as_object()
        .unwrap();
    let mut sources = BTreeSet::new();
    for (destination, source) in files {
        let source = source.as_str().unwrap();
        assert!(destination.starts_with("/usr/"), "{destination}");
        assert!(sources.insert(source), "{source} is installed twice");
        if !source.starts_with("../target/release/") {
            assert!(!bytes(source).is_empty(), "{source} is empty");
        }
    }
    assert_eq!(files["/usr/bin/iqleb"], "../target/release/iqleb");
}

#[test]
fn the_desktop_entry_is_translated_into_every_installer_language() {
    let config = json("tauri.conf.json");
    let template = config["bundle"]["linux"]["deb"]["desktopTemplate"]
        .as_str()
        .unwrap();
    let entry = text(template);
    let lines: BTreeSet<&str> = entry.lines().collect();
    for line in [
        "Name={{name}}",
        "Exec={{exec}} %F",
        "Icon={{icon}}",
        "Terminal=false",
    ] {
        assert!(lines.contains(line), "missing {line}");
    }
    let languages = json("tauri.windows.conf.json");
    let languages = languages["bundle"]["windows"]["nsis"]["languages"]
        .as_array()
        .unwrap();
    let codes: Vec<&str> = languages
        .iter()
        .map(|language| match language.as_str().unwrap() {
            "English" => "",
            "Arabic" => "[ar]",
            "Spanish" => "[es]",
            "French" => "[fr]",
            other => panic!("no desktop entry code for {other}"),
        })
        .collect();
    for code in codes {
        assert!(
            lines
                .iter()
                .any(|line| line.starts_with(&format!("Comment{code}="))),
            "no Comment{code}"
        );
    }
}
