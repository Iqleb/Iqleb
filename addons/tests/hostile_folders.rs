use iqleb_addons::{Status, StoreError};

use crate::common::{enabled, install, manifest, store};

fn is_invalid(status: &Status) -> bool {
    matches!(status, Status::Invalid(_))
}

#[test]
fn folders_with_hostile_names_are_listed_cleaned_and_never_enabled() {
    let (_home, store) = store();
    let mut names = vec!["-rf", "Upper", "a b", "\u{202e}gnp", "a"];
    if cfg!(unix) {
        names.extend(["x\u{1b}[2Jy", "con"]);
    }
    for name in &names {
        install(&store, name, &manifest("one"));
    }
    std::fs::write(store.folder().join("a-file"), "x").unwrap();
    let sheets = store.list().unwrap();
    assert_eq!(sheets.len(), names.len());
    for sheet in sheets {
        assert!(is_invalid(&sheet.status), "{sheet:?}");
        assert!(!sheet.folder.contains(['\u{1b}', '\u{202e}']));
        assert!(store.enable(&sheet, None).is_err());
    }
}

#[test]
fn a_name_never_leads_out_of_the_folder() {
    let (_home, store) = store();
    enabled(&store, "one");
    for name in ["..", ".", "", "../addons/one", "one/..", "./one", "one/"] {
        let missing = Err(StoreError::NotFound(name.to_string()));
        assert_eq!(store.show(name), missing, "{name}");
    }
}

#[test]
fn a_file_that_does_not_match_its_hash_or_is_missing_is_invalid() {
    let (_home, store) = store();
    install(&store, "one", &manifest("one"));
    let path = store.folder().join("one/run");
    std::fs::write(&path, "other").unwrap();
    assert!(is_invalid(&store.show("one").unwrap().status));
    std::fs::rename(&path, store.folder().join("one/moved")).unwrap();
    assert!(is_invalid(&store.show("one").unwrap().status));
}

#[test]
fn a_file_that_is_not_listed_changes_nothing() {
    let (_home, store) = store();
    enabled(&store, "one");
    std::fs::write(store.folder().join("one/extra"), "x").unwrap();
    assert_eq!(store.show("one").unwrap().status, Status::Enabled);
}

#[cfg(unix)]
mod unix {
    use std::os::unix::fs::{symlink, PermissionsExt};

    use super::*;

    #[test]
    fn a_linked_file_is_refused() {
        for name in ["run", "addon.json", "LICENSE"] {
            let (home, store) = store();
            install(&store, "one", &manifest("one"));
            let path = store.folder().join("one").join(name);
            let target = home.path().join(name);
            std::fs::rename(&path, &target).unwrap();
            symlink(&target, &path).unwrap();
            assert!(is_invalid(&store.show("one").unwrap().status), "{name}");
        }
    }

    #[test]
    fn a_linked_addon_folder_is_refused() {
        let (home, store) = store();
        install(&store, "one", &manifest("one"));
        let moved = home.path().join("moved");
        std::fs::rename(store.folder().join("one"), &moved).unwrap();
        symlink(&moved, store.folder().join("one")).unwrap();
        assert!(is_invalid(&store.show("one").unwrap().status));
    }

    #[test]
    fn a_linked_store_folder_is_refused() {
        let (home, store) = store();
        enabled(&store, "one");
        let moved = home.path().join("moved");
        std::fs::rename(store.folder(), &moved).unwrap();
        symlink(&moved, store.folder()).unwrap();
        assert!(matches!(store.list(), Err(StoreError::Io { .. })));
        let route = iqleb_formats::addon_route("heic", "png").unwrap();
        assert!(store.resolve(route).is_err());
    }

    #[test]
    fn a_pipe_in_place_of_a_file_does_not_hang() {
        for name in ["addon.json", "run"] {
            let (_home, store) = store();
            install(&store, "one", &manifest("one"));
            let folder = store.folder().join("one");
            std::fs::rename(folder.join(name), folder.join("moved")).unwrap();
            let made = std::process::Command::new("mkfifo")
                .arg(folder.join(name))
                .status();
            assert!(made.unwrap().success());
            assert!(is_invalid(&store.show("one").unwrap().status), "{name}");
        }
    }

    #[test]
    fn a_file_every_user_can_change_is_refused() {
        for name in ["", "addon.json", "run"] {
            let (_home, store) = store();
            install(&store, "one", &manifest("one"));
            let path = store.folder().join("one").join(name);
            std::fs::set_permissions(&path, PermissionsExt::from_mode(0o777)).unwrap();
            assert!(is_invalid(&store.show("one").unwrap().status), "{name:?}");
        }
    }

    #[test]
    fn what_the_store_writes_is_private_to_the_user() {
        let (home, store) = store();
        enabled(&store, "one");
        for (name, mode) in [("", 0o700), ("addons", 0o700), ("addons.lock.json", 0o600)] {
            let path = home.path().join("iqleb").join(name);
            let found = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
            assert_eq!(found, mode, "{name}");
        }
    }
}
