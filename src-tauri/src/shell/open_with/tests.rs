use super::super::registry::HkcuSandbox;
use super::*;
use winreg::enums::KEY_ALL_ACCESS;

fn classes() -> Vec<String> {
    RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(r"Software\Classes")
        .map(|key| key.enum_keys().map(Result::unwrap).collect())
        .unwrap_or_default()
}

#[test]
fn registering_writes_one_key_that_claims_no_file_type() {
    let _sandbox = HkcuSandbox::new();
    register().unwrap();
    assert_eq!(classes(), ["Applications"]);
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let key = hkcu.open_subkey(key_path()).unwrap();
    assert_eq!(
        key.enum_keys().map(Result::unwrap).collect::<Vec<_>>(),
        ["shell", "SupportedTypes"]
    );
    let command: String = key
        .open_subkey(r"shell\open\command")
        .unwrap()
        .get_value("")
        .unwrap();
    assert!(command.ends_with("\" \"%1\""), "{command}");
    assert!(is_current(&hkcu, &command));
}

#[test]
fn registering_again_repairs_missing_values_without_replacing_another_command() {
    let _sandbox = HkcuSandbox::new();
    register().unwrap();
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let command = command().unwrap();
    let open = |sub: &str| {
        hkcu.open_subkey_with_flags(format!(r"{}\{sub}", key_path()), KEY_ALL_ACCESS)
            .unwrap()
    };
    open("SupportedTypes").delete_value(".json").unwrap();
    register().unwrap();
    assert!(is_current(&hkcu, &command));
    open(r"shell\open\command")
        .set_value("", &"another app")
        .unwrap();
    register().unwrap();
    assert!(!is_current(&hkcu, &command));
    unregister().unwrap();
    assert_eq!(
        open(r"shell\open\command")
            .get_value::<String, _>("")
            .unwrap(),
        "another app"
    );
}

#[test]
fn unregistering_removes_only_the_key_of_iqleb() {
    let _sandbox = HkcuSandbox::new();
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let other = r"Software\Classes\Applications\other.exe";
    hkcu.create_subkey(other).unwrap();
    register().unwrap();
    unregister().unwrap();
    assert!(hkcu.open_subkey(key_path()).is_err());
    assert!(hkcu.open_subkey(other).is_ok());
    unregister().unwrap();
}

#[test]
fn every_listed_type_is_one_iqleb_reads() {
    for ext in EXTENSIONS {
        assert!(iqleb_core::INPUT_EXTENSIONS.contains(&ext), "{ext}");
    }
}

#[test]
fn a_preexisting_registration_for_the_same_name_is_untouched() {
    let _sandbox = HkcuSandbox::new();
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let (key, _) = hkcu.create_subkey(key_path()).unwrap();
    let (open, _) = key.create_subkey(r"shell\open\command").unwrap();
    open.set_value("", &"another installation").unwrap();
    register().unwrap();
    unregister().unwrap();
    let key = hkcu.open_subkey(key_path()).unwrap();
    let open = key.open_subkey(r"shell\open\command").unwrap();
    assert_eq!(
        open.get_value::<String, _>("").unwrap(),
        "another installation"
    );
    assert!(key.open_subkey("SupportedTypes").is_err());
}

#[test]
fn cleanup_keeps_additions_to_our_registration() {
    let _sandbox = HkcuSandbox::new();
    register().unwrap();
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let (key, _) = hkcu.create_subkey(key_path()).unwrap();
    key.set_value("Other", &"preserve").unwrap();
    key.create_subkey("OtherVerb").unwrap();
    let (types, _) = key.create_subkey("SupportedTypes").unwrap();
    types.set_value(".other", &"").unwrap();
    register().unwrap();
    unregister().unwrap();
    let key = hkcu.open_subkey(key_path()).unwrap();
    assert_eq!(key.get_value::<String, _>("Other").unwrap(), "preserve");
    assert!(key.open_subkey("OtherVerb").is_ok());
    let types = key.open_subkey("SupportedTypes").unwrap();
    assert!(types.get_raw_value(".other").is_ok());
    assert!(types.get_raw_value(".json").is_err());
    assert!(key.open_subkey("shell").is_err());
}
