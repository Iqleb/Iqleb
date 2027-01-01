use super::*;
use iqleb_formats::INPUT_EXTENSIONS;
use std::sync::{Mutex, MutexGuard, PoisonError};
use windows_sys::Win32::System::Registry::{RegOverridePredefKey, HKEY_CURRENT_USER as RAW_HKCU};
use winreg::enums::KEY_ALL_ACCESS;

static HKCU_OVERRIDE: Mutex<()> = Mutex::new(());

#[test]
fn compressed_registry_verbs_are_filtered_repaired_and_removed() {
    use iqleb_formats::COMPRESSION_EXTENSIONS;

    let _sandbox = HkcuSandbox::new();
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    register().unwrap();
    for ext in COMPRESSION_EXTENSIONS {
        let verb = hkcu.open_subkey(base_key_path(ext)).expect("wrapper verb");
        let filter: String = verb.get_value("AppliesTo").unwrap();
        assert!(filter.contains(&format!(r#"System.FileName:~>".csv.{ext}""#)));
        assert!(filter.contains(&format!(r#"System.FileName:~>".ndjson.{ext}""#)));
        assert!(!filter.contains("parquet"));
        assert!(!filter.contains("docx"));
        let inner = verb.open_subkey("shell").unwrap();
        let csv = inner
            .enum_keys()
            .map(Result::unwrap)
            .find(|name| name.ends_with("Tocsv"))
            .unwrap();
        let csv = inner.open_subkey(csv).unwrap();
        let filter: String = csv.get_value("AppliesTo").unwrap();
        assert!(!filter.contains(&format!(".csv.{ext}")));
        assert!(filter.contains(&format!(".jsonl.{ext}")));
        assert!(!registered_menu_labels(&hkcu, ext)
            .iter()
            .any(|label| label == "to PNG"));
        for name in inner.enum_keys().map(Result::unwrap).skip(1) {
            let to = OutputFormat::from_token(name.split_once("To").unwrap().1).unwrap();
            let key = inner.open_subkey_with_flags(name, KEY_ALL_ACCESS).unwrap();
            let filter: String = key.get_value("AppliesTo").unwrap();
            for input_ext in INPUT_EXTENSIONS {
                let input = InputFormat::from_extension(input_ext).unwrap();
                assert_eq!(
                    filter.contains(&format!(r#"System.FileName:~>".{input_ext}.{ext}""#)),
                    input.reads_compressed() && offers(input, to)
                );
            }
        }
        let verb = hkcu
            .open_subkey_with_flags(base_key_path(ext), KEY_ALL_ACCESS)
            .unwrap();
        verb.set_value("AppliesTo", &"stale predicate").unwrap();
        self_heal_if_needed();
        assert_eq!(
            hkcu.open_subkey(base_key_path(ext))
                .unwrap()
                .get_value::<String, _>("AppliesTo")
                .unwrap(),
            compressed_applies_to(ext, None)
        );
        remove_verb_if_present(&hkcu, ext).unwrap();
        self_heal_if_needed();
        assert!(hkcu.open_subkey(base_key_path(ext)).is_ok());
    }
    hkcu.create_subkey(format!(r"{}\OtherApplication", shell_key_path("gz")))
        .unwrap();
    assert!(hkcu.open_subkey(base_key_path("doc")).is_err());
    for ext in INPUT_EXTENSIONS {
        remove_verb_if_present(&hkcu, ext).unwrap();
    }
    assert!(
        hkcu_verbs_present(),
        "wrapper-only remnants must be detected"
    );
    self_heal_if_needed();
    assert!(hkcu.open_subkey(base_key_path("csv")).is_ok());
    unregister().unwrap();
    assert!(!hkcu_verbs_present());
    for ext in COMPRESSION_EXTENSIONS {
        assert!(hkcu.open_subkey(base_key_path(ext)).is_err());
    }
    assert!(hkcu
        .open_subkey(format!(r"{}\OtherApplication", shell_key_path("gz")))
        .is_ok());
}

pub(in crate::shell) struct HkcuSandbox {
    _lock: MutexGuard<'static, ()>,
    scratch: RegKey,
    path: String,
}

impl HkcuSandbox {
    pub(in crate::shell) fn new() -> Self {
        let lock = HKCU_OVERRIDE.lock().unwrap_or_else(PoisonError::into_inner);
        let path = format!(r"Software\IqlebTest\hkcu-{}", std::process::id());
        let (scratch, _) = RegKey::predef(HKEY_CURRENT_USER)
            .create_subkey(&path)
            .expect("create the scratch HKCU subtree");
        let status = unsafe { RegOverridePredefKey(RAW_HKCU, scratch.raw_handle() as _) };
        assert_eq!(status, 0, "RegOverridePredefKey(scratch) failed");
        HkcuSandbox {
            _lock: lock,
            scratch,
            path,
        }
    }
}

impl Drop for HkcuSandbox {
    fn drop(&mut self) {
        unsafe { RegOverridePredefKey(RAW_HKCU, std::ptr::null_mut()) };
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        let _ = hkcu.delete_subkey_all(&self.path);
        let _ = hkcu.delete_subkey(r"Software\IqlebTest");
        let _ = &self.scratch;
    }
}

#[test]
fn register_then_unregister_round_trips_the_hkcu_verb_key() {
    let _sandbox = HkcuSandbox::new();

    let registered = register().expect("register should succeed");
    assert!(registered > 0, "should register at least one extension");

    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let verb_key = hkcu
        .open_subkey(base_key_path("csv"))
        .expect("registered verb key should exist under HKCU");
    let mui_verb: String = verb_key
        .get_value("MUIVerb")
        .expect("verb key should carry a MUIVerb value");
    assert_eq!(mui_verb, MENU_TITLE);

    let sub_commands: String = verb_key
        .get_value("SubCommands")
        .expect("verb key should carry a SubCommands value");
    assert_eq!(sub_commands, "");

    let unregistered = unregister().expect("unregister should succeed");
    assert!(unregistered > 0, "should unregister at least one extension");

    assert!(
        hkcu.open_subkey(base_key_path("csv")).is_err(),
        "verb key should be gone after unregister"
    );
}

#[test]
fn hkcu_verbs_present_tracks_register_and_unregister() {
    let _sandbox = HkcuSandbox::new();

    assert!(!hkcu_verbs_present(), "scratch hive starts empty");
    register().expect("register should succeed");
    assert!(hkcu_verbs_present());
    unregister().expect("unregister should succeed");
    assert!(!hkcu_verbs_present());
}

#[test]
fn registering_again_drops_a_target_that_is_no_longer_offered() {
    let _sandbox = HkcuSandbox::new();
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let old_target = format!(r"{}\shell\99ToOld", base_key_path("csv"));
    hkcu.create_subkey(&old_target).unwrap();

    register().unwrap();

    assert!(hkcu.open_subkey(&old_target).is_err());
    assert!(hkcu.open_subkey(base_key_path("csv")).is_ok());
}

#[test]
fn an_extension_with_no_allowed_outputs_has_its_stale_verb_removed_and_none_created() {
    let _sandbox = HkcuSandbox::new();
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let ext = "synthetic";

    let (shell, _) = hkcu
        .create_subkey(shell_key_path(ext))
        .expect("seed stale extension shell key");
    shell
        .create_subkey("ConvertWithIqleb")
        .expect("seed stale Iqleb verb");

    assert!(
        remove_verb_if_present(&hkcu, ext).expect("removal should succeed"),
        "a stale verb present before the call must be reported as removed"
    );
    assert!(
        hkcu.open_subkey(base_key_path(ext)).is_err(),
        ".{ext} has no conversion target and must not keep a context-menu verb"
    );
}

fn registered_menu_labels(hkcu: &RegKey, ext: &str) -> Vec<String> {
    let shell = hkcu
        .open_subkey(format!(r"{}\shell", base_key_path(ext)))
        .expect("registered inner shell key");
    shell
        .enum_keys()
        .map(|name| {
            let name = name.expect("registered format key name");
            shell
                .open_subkey(name)
                .and_then(|key| key.get_value("MUIVerb"))
                .expect("registered format label")
        })
        .collect()
}

#[test]
fn delimited_registry_actions_are_family_closed_and_not_self_conversions() {
    let _sandbox = HkcuSandbox::new();
    register().expect("register should succeed");
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let offers = |ext: &str, action: &str| {
        registered_menu_labels(&hkcu, ext)
            .iter()
            .any(|label| label == action)
    };

    for action in ["to TSV", "to PSV", "to delimited text"] {
        assert!(offers("csv", action), "{action}");
        assert!(!offers("png", action), "{action}");
    }
    assert!(!offers("tsv", "to TSV"));
    assert!(!offers("psv", "to PSV"));
}

#[test]
fn no_registry_action_offers_microdvd_which_needs_a_frame_rate() {
    let _sandbox = HkcuSandbox::new();
    register().expect("register should succeed");
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);

    let captions = registered_menu_labels(&hkcu, "srt");
    assert!(captions.iter().any(|label| label == "to WebVTT"));
    assert!(!captions.iter().any(|label| label == "to MicroDVD"));
    assert!(registered_menu_labels(&hkcu, "sub")
        .iter()
        .any(|label| label == "to SRT"));
}

#[test]
fn self_heal_rewrites_a_stale_exe_path() {
    let _sandbox = HkcuSandbox::new();
    register().expect("register should succeed");

    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let cmd = hkcu
        .open_subkey_with_flags(probe_command_path(), KEY_ALL_ACCESS)
        .expect("probe command key should exist after register");
    cmd.set_value(
        "",
        &r#""C:\somewhere\else\iqleb-app.exe" open-in-excel "%1""#,
    )
    .expect("overwrite the command with a stale exe path");

    self_heal_if_needed();

    let command: String = hkcu
        .open_subkey(probe_command_path())
        .and_then(|key| key.get_value(""))
        .expect("probe command should still exist after self-heal");
    let exe = std::env::current_exe()
        .expect("current_exe")
        .display()
        .to_string();
    assert!(
        command.contains(&exe),
        "self-heal should re-point the command at the running exe; got: {command}"
    );
}

#[test]
fn unregister_leaves_no_empty_key_and_keeps_what_others_stored() {
    let _sandbox = HkcuSandbox::new();
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let associations = r"Software\Classes\SystemFileAssociations";
    let (json, _) = hkcu
        .create_subkey(format!(r"{associations}\.json"))
        .unwrap();
    json.set_value("PerceivedType", &"text").unwrap();

    register().unwrap();
    unregister().unwrap();

    let left: Vec<String> = hkcu
        .open_subkey(associations)
        .unwrap()
        .enum_keys()
        .map(Result::unwrap)
        .collect();
    assert_eq!(left, [".json"]);
    assert_eq!(
        json.get_value::<String, _>("PerceivedType").unwrap(),
        "text"
    );
}
