use iqleb_addons::{Refusal, Status, Store, StoreError};
use iqleb_formats::{addon_route, AddonRoute};
use serde_json::{json, Value};

use crate::common::{enabled, install, lock_text, manifest, store};

fn heic_png() -> &'static AddonRoute {
    addon_route("heic", "png").unwrap()
}

#[test]
fn a_store_that_was_never_used_is_off_and_creates_nothing() {
    let home = tempfile::tempdir().unwrap();
    let store = Store::at(home.path().join("iqleb"));
    assert!(!store.is_on().unwrap());
    assert_eq!(store.list(), Err(StoreError::Off));
    assert_eq!(store.resolve(heic_png()), Err(Refusal::Missing));
    assert_eq!(std::fs::read_dir(home.path()).unwrap().count(), 0);
}

#[test]
fn detected_is_not_enabled_and_enabling_pins_every_hash() {
    let (home, store) = store();
    install(&store, "one", &manifest("one"));
    let sheet = store.show("one").unwrap();
    assert_eq!(sheet.status, Status::Detected);
    let disabled = Err(Refusal::Disabled("one".to_string()));
    assert_eq!(store.resolve(heic_png()), disabled);
    store.enable(&sheet, None).unwrap();
    assert_eq!(store.show("one").unwrap().status, Status::Enabled);
    let lock = lock_text(home.path());
    let manifest = sheet.manifest.unwrap();
    for hash in manifest.files.values().chain(sheet.fingerprint.as_ref()) {
        assert!(lock.contains(hash.as_str()));
    }
    let found = store.resolve(heic_png()).unwrap();
    assert_eq!(found.executable, store.folder().join("one/run"));
    assert_eq!(found.fingerprint, sheet.fingerprint.unwrap());
}

#[test]
fn a_changed_file_stops_the_addon_until_it_is_enabled_again() {
    for (name, text) in [("run", "other"), ("LICENSE", "paid"), ("addon.json", "{}")] {
        let (_home, store) = store();
        enabled(&store, "one");
        let path = store.folder().join("one").join(name);
        let before = std::fs::read(&path).unwrap();
        std::fs::write(&path, text).unwrap();
        let changed = Err(Refusal::Changed("one".to_string()));
        assert_eq!(store.resolve(heic_png()), changed, "{name}");
        std::fs::write(&path, before).unwrap();
        assert_eq!(store.resolve(heic_png()), changed, "{name} put back");
        let sheet = store.show("one").unwrap();
        assert_eq!(sheet.status, Status::Changed);
        store.enable(&sheet, None).unwrap();
        assert!(store.resolve(heic_png()).is_ok());
    }
}

#[test]
fn listing_notices_a_change_and_a_wrong_file_is_not_enabled_again() {
    let (_home, store) = store();
    enabled(&store, "one");
    std::fs::write(store.folder().join("one/run"), "other").unwrap();
    let sheets = store.list().unwrap();
    assert_eq!(sheets[0].status, Status::Changed);
    let result = store.enable(&sheets[0], None);
    assert!(matches!(result, Err(StoreError::NotUsable { .. })));
}

#[test]
fn an_addon_that_changed_after_it_was_shown_is_not_enabled() {
    let (_home, store) = store();
    install(&store, "one", &manifest("one"));
    let shown = store.show("one").unwrap();
    let mut other = manifest("one");
    other["name"] = json!("Something else");
    install(&store, "one", &other);
    let changed = Err(StoreError::ChangedSinceShown("one".to_string()));
    assert_eq!(store.enable(&shown, None), changed);
    assert_eq!(store.show("one").unwrap().status, Status::Detected);
}

#[test]
fn two_addons_for_one_route_are_refused_until_one_is_preferred() {
    let (_home, store) = store();
    enabled(&store, "one");
    enabled(&store, "two");
    let several = Err(Refusal::Several(vec!["one".into(), "two".into()]));
    assert_eq!(store.resolve(heic_png()), several);
    let unknown = store.prefer("two", "heic", "webp");
    assert!(matches!(unknown, Err(StoreError::NoSuchRoute { .. })));
    store.prefer("two", "heic", "png").unwrap();
    assert_eq!(store.resolve(heic_png()).unwrap().manifest.id, "two");
    assert_eq!(store.show("two").unwrap().preferred, ["heic:png"]);
    let wav = addon_route("aac", "wav").unwrap();
    assert!(matches!(store.resolve(wav), Err(Refusal::Several(_))));
    store.disable("two").unwrap();
    assert_eq!(store.resolve(heic_png()).unwrap().manifest.id, "one");
    assert!(store.show("two").unwrap().preferred.is_empty());
}

#[test]
fn off_disable_and_remove_stop_an_addon() {
    let (_home, store) = store();
    enabled(&store, "one");
    store.set_on(false).unwrap();
    assert_eq!(store.resolve(heic_png()), Err(Refusal::Missing));
    store.set_on(true).unwrap();
    assert!(store.resolve(heic_png()).is_ok());
    store.disable("one").unwrap();
    assert!(store.folder().join("one/run").exists());
    let again = Err(StoreError::NotEnabled("one".to_string()));
    assert_eq!(store.disable("one"), again);
    store.remove("one").unwrap();
    assert!(!store.folder().join("one").exists());
    assert_eq!(store.resolve(heic_png()), Err(Refusal::Missing));
}

#[test]
fn an_addon_for_another_computer_is_listed_and_not_enabled() {
    let (_home, store) = store();
    let other = if cfg!(windows) {
        "linux-x86_64"
    } else {
        "windows-x86_64"
    };
    let mut value = manifest("one");
    value["executable"] = json!({ other: "run" });
    install(&store, "one", &value);
    let sheet = store.show("one").unwrap();
    assert_eq!(sheet.status, Status::NotForThisComputer);
    assert!(store.enable(&sheet, None).is_err());
}

#[test]
fn a_program_is_confirmed_by_its_full_path_and_never_searched_for() {
    let (home, store) = store();
    let mut value = manifest("one");
    value["permissions"]["program"] = json!({
        "name": "Example converter", "purpose": "Decodes.",
        "versionArgs": ["--version"], "minVersion": "1.0"
    });
    install(&store, "one", &value);
    let sheet = store.show("one").unwrap();
    let program = std::env::current_exe().unwrap();
    let script = home.path().join("tool.CMD");
    std::fs::copy(&program, &script).unwrap();
    let relative = std::path::Path::new("tool");
    for wrong in [None, Some(relative), Some(home.path()), Some(&script)] {
        let result = store.enable(&sheet, wrong);
        assert!(matches!(result, Err(StoreError::Program(_))), "{wrong:?}");
    }
    store.enable(&sheet, Some(&program)).unwrap();
    let found = store.resolve(heic_png()).unwrap();
    assert_eq!(found.program.as_ref(), Some(&program));
    install(&store, "two", &manifest("two"));
    let inside = store.folder().join("one/ffmpeg");
    std::fs::copy(&program, &inside).unwrap();
    let error = store.enable(&sheet, Some(&inside)).unwrap_err().to_string();
    assert!(error.contains("is in the add-ons folder"), "{error}");
    let unwanted = store.enable(&store.show("two").unwrap(), Some(&program));
    assert!(matches!(unwanted, Err(StoreError::Program(_))));
}

#[test]
fn a_damaged_lock_file_stops_every_addon_and_is_not_overwritten() {
    for text in [
        "",
        "{",
        r#"{"version":2,"on":true,"enabled":{},"preferred":{}}"#,
        r#"{"version":1,"on":true,"enabled":{},"preferred":{},"x":1}"#,
    ] {
        let (home, store) = store();
        enabled(&store, "one");
        let path = home.path().join("iqleb/addons.lock.json");
        std::fs::write(&path, text).unwrap();
        let result = store.resolve(heic_png());
        assert!(matches!(result, Err(Refusal::Store(StoreError::Io { .. }))));
        assert!(store.set_on(true).is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), text);
    }
}

fn without(id: &str, kept: serde_json::Value) -> serde_json::Value {
    let mut value = manifest(id);
    value["routes"] = json!([kept]);
    value
}

#[test]
fn an_addon_that_does_not_do_the_conversion_never_gets_in_its_way() {
    let (home, store) = store();
    install(
        &store,
        "one",
        &without("one", json!({ "input": "heic", "output": "png" })),
    );
    store.enable(&store.show("one").unwrap(), None).unwrap();
    std::fs::write(store.folder().join("one/run"), "other").unwrap();
    let changed = Err(Refusal::Changed("one".to_string()));
    assert_eq!(store.resolve(heic_png()), changed);
    let wav = addon_route("aac", "wav").unwrap();
    assert_eq!(store.resolve(wav), Err(Refusal::Missing));
    std::fs::rename(store.folder().join("one"), home.path().join("gone")).unwrap();
    assert_eq!(store.resolve(heic_png()), Err(Refusal::Missing));
}

#[test]
fn a_changed_preferred_addon_is_never_replaced_by_another() {
    let (_home, store) = store();
    enabled(&store, "one");
    enabled(&store, "two");
    store.prefer("two", "heic", "png").unwrap();
    std::fs::write(store.folder().join("two/run"), "other").unwrap();
    for _ in 0..2 {
        let changed = Err(Refusal::Changed("two".to_string()));
        assert_eq!(store.resolve(heic_png()), changed);
    }
    let prefer = store.prefer("two", "aac", "wav");
    assert_eq!(prefer, Err(StoreError::NotEnabled("two".to_string())));
}

#[test]
fn enabling_a_version_without_a_route_forgets_the_choice_for_it() {
    let (_home, store) = store();
    enabled(&store, "one");
    store.prefer("one", "heic", "png").unwrap();
    store.prefer("one", "aac", "wav").unwrap();
    install(
        &store,
        "one",
        &without("one", json!({ "input": "aac", "output": "wav" })),
    );
    store.enable(&store.show("one").unwrap(), None).unwrap();
    assert_eq!(store.show("one").unwrap().preferred, ["aac:wav"]);
}

#[test]
fn a_lock_file_of_a_newer_iqleb_is_named() {
    let (home, store) = store();
    let path = home.path().join("iqleb/addons.lock.json");
    std::fs::write(&path, r#"{"version":2,"later":1}"#).unwrap();
    let error = store.is_on().unwrap_err().to_string();
    assert!(error.contains("it was written by a newer Iqleb"), "{error}");
}

#[test]
fn a_folder_that_is_not_an_id_is_left_for_the_user_to_delete() {
    let (_home, store) = store();
    install(&store, "Upper", &manifest("one"));
    let error = store.removable("Upper").unwrap_err().to_string();
    assert!(error.contains("delete the folder yourself"), "{error}");
}

#[test]
fn a_missing_preferred_addon_is_never_replaced_by_another() {
    let (home, store) = store();
    enabled(&store, "good");
    enabled(&store, "other");
    store.prefer("good", "heic", "png").unwrap();
    std::fs::rename(store.folder().join("good"), home.path().join("away")).unwrap();
    let changed = Err(Refusal::Changed("good".to_string()));
    assert_eq!(store.resolve(heic_png()), changed);
}

#[test]
fn a_list_that_grew_too_long_is_not_written() {
    let (home, store) = store();
    enabled(&store, "one");
    let mut lock: Value = serde_json::from_str(&lock_text(home.path())).unwrap();
    let mut pinned = lock["enabled"]["one"].clone();
    for number in 0..250 {
        pinned["files"][format!("{number:0100}")] = pinned["files"]["run"].clone();
    }
    let mut number = 0;
    while serde_json::to_vec_pretty(&lock).unwrap().len() < 4 * 1024 * 1024 - 60_000 {
        lock["enabled"][format!("many-{number}")] = pinned.clone();
        number += 1;
    }
    let path = home.path().join("iqleb/addons.lock.json");
    std::fs::write(path, serde_json::to_vec_pretty(&lock).unwrap()).unwrap();
    let mut value = manifest("large");
    for number in 0..250 {
        value["files"][format!("{number:0100}")] = value["files"]["run"].clone();
    }
    for id in ["large", "larger"] {
        value["id"] = json!(id);
        install(&store, id, &value);
        for number in 0..250 {
            let file = store.folder().join(id).join(format!("{number:0100}"));
            std::fs::write(file, "the program").unwrap();
        }
    }
    let refused = ["large", "larger"]
        .iter()
        .find_map(|id| store.enable(&store.show(id).unwrap(), None).err())
        .unwrap()
        .to_string();
    assert!(refused.contains("too many add-ons"), "{refused}");
    store.disable("one").unwrap();
}
