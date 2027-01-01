use std::fs::File;
use std::time::{Duration, SystemTime};

use super::*;
use crate::test_support::file_names;

const TRUNCATED: &[u8] =
    b"{\n  \"language\": \"ar\",\n  \"target\": \"csv\",\n  \"recent\": [\"/h/a.csv\", \"/h/b";

fn save_width(path: &Path) {
    update_settings_file(path, serde_json::json!({ "windowWidth": 900.0 })).unwrap();
}

#[test]
fn a_truncated_file_is_kept_aside_and_defaults_are_used() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.json");
    std::fs::write(&path, TRUNCATED).unwrap();

    assert!(read_settings_file(&path).is_empty());
    assert!(!path.exists());
    assert_eq!(
        std::fs::read(dir.path().join("settings.json.corrupt")).unwrap(),
        TRUNCATED
    );
    save_width(&path);
    let settings = read_settings_file(&path);
    assert_eq!(settings.len(), 1);
    assert_eq!(settings.get("windowWidth"), Some(&Value::from(900.0)));
}

#[test]
fn invalid_json_and_non_object_values_are_kept_aside() {
    for damaged in [
        &b"not json at all"[..],
        b"{\"a\": }",
        b"[1, 2, 3]",
        b"42",
        b"null",
        b"\"text\"",
        b"\xff\xfe\x00",
    ] {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        std::fs::write(&path, damaged).unwrap();

        save_width(&path);

        assert_eq!(
            std::fs::read(dir.path().join("settings.json.corrupt")).unwrap(),
            damaged
        );
        assert_eq!(read_settings_file(&path).len(), 1);
    }
}

#[test]
fn a_missing_empty_or_valid_file_leaves_no_copy() {
    for contents in [None, Some(&b""[..]), Some(&b"{\"language\":\"ar\"}"[..])] {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        if let Some(contents) = contents {
            std::fs::write(&path, contents).unwrap();
        }

        assert!(read_settings_file(&path).len() <= 1);
        save_width(&path);

        assert!(!file_names(dir.path())
            .iter()
            .any(|name| name.contains("corrupt")));
        assert_eq!(
            read_settings_file(&path).get("windowWidth"),
            Some(&Value::from(900.0))
        );
    }
}

#[test]
fn a_later_damaged_file_never_overwrites_an_earlier_copy() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.json");
    for damaged in [b"first".as_slice(), b"second", b"third"] {
        std::fs::write(&path, damaged).unwrap();
        save_width(&path);
        save_width(&path);
    }
    let kept = |name: &str| std::fs::read(dir.path().join(name)).unwrap();
    assert_eq!(kept("settings.json.corrupt"), b"first");
    assert_eq!(kept("settings.json.corrupt.1"), b"second");
    assert_eq!(kept("settings.json.corrupt.2"), b"third");
}

#[test]
fn at_most_eight_copies_are_kept_and_the_oldest_is_reused() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.json");
    for round in 0..8 {
        std::fs::write(&path, format!("damaged {round}")).unwrap();
        save_width(&path);
    }
    let names = file_names(dir.path());
    assert_eq!(names.len(), 10);
    let epoch = SystemTime::UNIX_EPOCH;
    for (index, name) in names
        .iter()
        .filter(|name| name.contains("corrupt"))
        .enumerate()
    {
        let file = File::options()
            .write(true)
            .open(dir.path().join(name))
            .unwrap();
        let age = if name.as_str() == "settings.json.corrupt.3" {
            1
        } else {
            1_000 + index as u64
        };
        file.set_modified(epoch + Duration::from_secs(age)).unwrap();
    }

    std::fs::write(&path, "damaged 8").unwrap();
    save_width(&path);

    assert_eq!(file_names(dir.path()), names);
    let kept = |name: &str| std::fs::read(dir.path().join(name)).unwrap();
    assert_eq!(kept("settings.json.corrupt.3"), b"damaged 8");
    assert_eq!(kept("settings.json.corrupt"), b"damaged 0");
    assert_eq!(kept("settings.json.corrupt.7"), b"damaged 7");
}

#[test]
fn a_save_after_recovery_leaves_the_kept_copy_alone() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.json");
    std::fs::write(&path, TRUNCATED).unwrap();
    for _ in 0..3 {
        save_width(&path);
    }
    assert_eq!(
        std::fs::read(dir.path().join("settings.json.corrupt")).unwrap(),
        TRUNCATED
    );
    assert_eq!(file_names(dir.path()).len(), 3);
}
