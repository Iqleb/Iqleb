use super::super::registry::HkcuSandbox;
use super::*;

fn values(ext: &str) -> Option<Vec<String>> {
    let key = RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(key_path(ext))
        .ok()?;
    Some(key.enum_values().map(|value| value.unwrap().0).collect())
}

fn claim(ext: &str) {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let (key, _) = hkcu.create_subkey(key_path(ext)).unwrap();
    key.set_value("", &"Other.File").unwrap();
}

#[test]
fn only_a_type_nobody_knows_gets_a_key_and_it_names_no_program() {
    let _sandbox = HkcuSandbox::new();
    claim("json");
    let extensions = || ["parquet", "json", "mp3"].into_iter();
    assert!(add_missing(extensions(), |ext| ext == "mp3").0);
    assert_eq!(values("parquet").unwrap(), [MARKER]);
    assert_eq!(values("json").unwrap(), [""]);
    assert_eq!(values("mp3"), None);
    assert!(!add_missing(extensions(), |ext| ext == "mp3").0);
}

#[test]
fn removing_leaves_what_other_programs_wrote() {
    let _sandbox = HkcuSandbox::new();
    claim("json");
    add_missing(["parquet", "orc", "json", "dropped"].into_iter(), |_| false)
        .1
        .unwrap();
    claim("orc");
    RegKey::predef(HKEY_CURRENT_USER)
        .create_subkey(key_path("avro"))
        .unwrap();
    assert!(remove_added().0);
    assert_eq!(values("parquet"), None);
    assert_eq!(values("dropped"), None);
    assert_eq!(values("orc").unwrap(), [""]);
    assert_eq!(values("json").unwrap(), [""]);
    assert_eq!(values("avro").unwrap(), Vec::<String>::new());
    assert!(!remove_added().0);
}

#[test]
fn one_key_that_fails_does_not_keep_the_others_and_is_reported() {
    let done = std::cell::RefCell::new(Vec::new());
    let (changed, outcome) = change_each([1, 2, 3].into_iter(), |item| {
        if item == 2 {
            return Err(ErrorKind::PermissionDenied.into());
        }
        done.borrow_mut().push(item);
        Ok(())
    });
    assert!(changed);
    assert_eq!(outcome.unwrap_err().kind(), ErrorKind::PermissionDenied);
    assert_eq!(done.into_inner(), [1, 3]);
    assert!(!change_each([2].into_iter(), |_| Err(ErrorKind::NotFound.into())).0);
}

#[test]
fn every_type_of_the_package_menu_is_covered() {
    for ext in ["parquet", "sqlite", "jsonl", "ts", "gz"] {
        assert!(extensions().any(|covered| covered == ext), "{ext}");
    }
}

#[test]
fn discovery_failure_is_reported_after_removing_accessible_markers() {
    let _sandbox = HkcuSandbox::new();
    add_missing(["parquet"].into_iter(), |_| false).1.unwrap();
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let entries = [
        Err(ErrorKind::PermissionDenied.into()),
        Ok(".parquet".to_owned()),
    ];
    let (changed, result) = remove_entries(&hkcu, entries.into_iter());
    assert!(changed);
    assert_eq!(values("parquet"), None);
    assert_eq!(result.unwrap_err().kind(), ErrorKind::PermissionDenied);
}

#[test]
fn persistent_discovery_errors_stop_after_cleaning_known_markers() {
    let _sandbox = HkcuSandbox::new();
    add_missing(["parquet"].into_iter(), |_| false).1.unwrap();
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let entries = std::iter::once(Ok(".parquet".to_owned())).chain((0..).map(|index| {
        assert!(index < 2);
        Err(ErrorKind::PermissionDenied.into())
    }));
    let (changed, result) = remove_entries(&hkcu, entries);
    assert!(changed);
    assert_eq!(values("parquet"), None);
    assert_eq!(result.unwrap_err().kind(), ErrorKind::PermissionDenied);
}
