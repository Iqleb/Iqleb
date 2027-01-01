use std::collections::BTreeSet;
use std::path::Path;

use iqleb_formats::{shell_input_extensions, COMPRESSION_EXTENSIONS};
use serde_json::Value;
use tauri::utils::config::{BundleTypeRole, FileAssociation, HandlerRank};

fn text(relative: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(relative);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()))
}

fn bundle(file: &str) -> serde_json::Map<String, Value> {
    let config: Value = serde_json::from_str(&text(file)).unwrap();
    config["bundle"].as_object().cloned().unwrap_or_default()
}

fn associations() -> Vec<FileAssociation> {
    serde_json::from_value(bundle("tauri.macos.conf.json")["fileAssociations"].clone()).unwrap()
}

#[test]
fn only_the_mac_bundle_declares_the_file_types_and_never_claims_them() {
    for file in [
        "tauri.conf.json",
        "tauri.linux.conf.json",
        "tauri.windows.conf.json",
    ] {
        assert!(!bundle(file).contains_key("fileAssociations"), "{file}");
    }
    for association in associations() {
        assert_eq!(association.role, BundleTypeRole::Viewer);
        assert_eq!(association.rank, HandlerRank::Alternate);
    }
}

#[test]
fn the_mac_file_types_are_exactly_the_ones_the_command_line_reads() {
    let mut declared = BTreeSet::new();
    for association in associations() {
        for ext in association.ext {
            assert!(declared.insert(ext.0.clone()), "{ext} is declared twice");
        }
    }
    let read: BTreeSet<String> = shell_input_extensions()
        .chain(COMPRESSION_EXTENSIONS.iter().copied())
        .map(str::to_owned)
        .collect();
    assert_eq!(declared, read);
}

#[test]
fn no_extension_is_hidden_behind_another_ones_content_type() {
    for association in associations() {
        if association.infer_content_types().is_empty() {
            continue;
        }
        if association.content_types.is_some() {
            assert_eq!(association.ext.len(), 1, "{:?}", association.ext);
            continue;
        }
        for ext in &association.ext {
            let alone = FileAssociation {
                ext: vec![ext.clone()],
                ..association.clone()
            };
            assert!(!alone.infer_content_types().is_empty(), "{ext}");
        }
    }
}

#[test]
fn opening_the_disk_image_shows_no_licence_dialog() {
    let mac = bundle("tauri.macos.conf.json");
    assert_eq!(mac.get("licenseFile"), Some(&Value::Null));
}

#[test]
fn the_mac_bundle_names_every_interface_language() {
    let plist = text("Info.plist");
    let locales = Path::new(env!("CARGO_MANIFEST_DIR")).join("../src/locales");
    for entry in std::fs::read_dir(locales).unwrap() {
        let entry = entry.unwrap();
        if !entry.file_type().unwrap().is_dir() {
            continue;
        }
        let code = entry.file_name().into_string().unwrap();
        let code = code.replace("zh-CN", "zh-Hans");
        assert!(
            plist.contains(&format!("<string>{code}</string>")),
            "{code}"
        );
    }
}

#[test]
fn the_mac_bundle_says_why_it_reads_protected_folders() {
    let plist = text("Info.plist");
    for folder in [
        "Desktop",
        "Documents",
        "Downloads",
        "RemovableVolumes",
        "NetworkVolumes",
    ] {
        let key = match folder {
            "RemovableVolumes" | "NetworkVolumes" => format!("NS{folder}UsageDescription"),
            _ => format!("NS{folder}FolderUsageDescription"),
        };
        assert!(plist.contains(&format!("<key>{key}</key>")), "{key}");
    }
}

#[test]
fn the_mac_bundle_declares_the_one_type_macos_does_not_know() {
    let plist =
        std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/Info.plist")).unwrap();
    let (_, declared) = plist
        .split_once("<key>UTImportedTypeDeclarations</key>")
        .unwrap_or_else(|| panic!("no imported types"));
    for wanted in [
        "<string>org.matroska.mkv</string>",
        "<string>public.movie</string>",
        "<key>public.filename-extension</key>",
        "<string>mkv</string>",
    ] {
        assert!(declared.contains(wanted), "{wanted}");
    }
}
