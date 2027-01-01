use serde_json::json;

use super::*;

fn absolute(name: &str) -> String {
    std::env::temp_dir().join(name).display().to_string()
}

#[test]
fn only_a_recorded_absolute_folder_is_known() {
    let known = KnownFolders::default();
    let picked = absolute("picked");
    known.record(Path::new(&picked));
    known.record(Path::new("relative"));

    assert!(known.knows(Path::new(&picked)));
    assert!(!known.knows(Path::new("relative")));
    assert!(!known.knows(Path::new(&absolute("other"))));
}

#[test]
fn stored_settings_make_their_folders_known() {
    let known = KnownFolders::default();
    let (default, recent) = (absolute("default"), absolute("recent"));
    let settings = json!({ "saveTo": default, "recentFolders": [recent, 7], "target": "csv" });
    known.record_stored(settings.as_object().unwrap());

    assert!(known.knows(Path::new(&default)));
    assert!(known.knows(Path::new(&recent)));
    assert!(!known.knows(Path::new("csv")));
}

#[test]
fn old_settings_without_saving_keys_load_with_nothing_known() {
    let known = KnownFolders::default();
    known.record_stored(json!({ "target": "parquet" }).as_object().unwrap());
    assert!(!known.knows(Path::new(&absolute("default"))));
}

#[test]
fn a_patch_keeps_only_folders_the_user_chose() {
    let known = KnownFolders::default();
    let (picked, forged) = (absolute("picked"), absolute("forged"));
    known.record(Path::new(&picked));

    let mut patch =
        json!({ "saveTo": forged, "recentFolders": [picked, forged, 3], "ifExists": "replace" });
    known.keep_known(&mut patch);
    assert_eq!(
        patch,
        json!({ "recentFolders": [picked], "ifExists": "replace" })
    );

    let mut patch = json!({ "saveTo": picked, "recentFolders": "nope" });
    known.keep_known(&mut patch);
    assert_eq!(patch, json!({ "saveTo": picked }));
}

#[test]
fn a_patch_may_always_return_to_next_to_the_original() {
    let known = KnownFolders::default();
    let mut patch = json!({ "saveTo": null });
    known.keep_known(&mut patch);
    assert_eq!(patch, json!({ "saveTo": null }));
}
