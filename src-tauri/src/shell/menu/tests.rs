use std::cell::Cell;
use std::collections::BTreeMap;
use std::path::Path;

use winreg::enums::{HKEY_CURRENT_USER, KEY_ALL_ACCESS};
use winreg::RegKey;

use super::super::registry::HkcuSandbox;
use super::SystemMenu;
use crate::shell_common::{heal_menu, register_menu, MenuForms};

#[derive(Default)]
struct SandboxMenu {
    signed: bool,
    package_renewed: Cell<bool>,
}

impl MenuForms for SandboxMenu {
    fn register_package(&self) -> Result<(), String> {
        self.package_renewed.set(true);
        if self.signed {
            return Ok(());
        }
        Err("0x800B0100".to_string())
    }
    fn renew_package(&self) -> Result<(), String> {
        self.register_package()
    }
    fn unregister_package(&self) -> Result<usize, String> {
        Ok(0)
    }
    fn package_registered(&self) -> bool {
        false
    }
    fn package_complete(&self) -> bool {
        false
    }
    fn register_verbs(&self) -> Result<usize, String> {
        SystemMenu.register_verbs()
    }
    fn renew_verbs(&self) {
        SystemMenu.renew_verbs();
    }
    fn unregister_verbs(&self) -> Result<usize, String> {
        SystemMenu.unregister_verbs()
    }
    fn verbs_present(&self) -> bool {
        SystemMenu.verbs_present()
    }
    fn self_packaged(&self) -> bool {
        false
    }
    fn owned_by_another_copy(&self) -> bool {
        super::super::registry::verbs_name_only_other_copies()
    }
    fn register_open_with(&self) -> Result<(), String> {
        SystemMenu.register_open_with()
    }
    fn unregister_open_with(&self) -> Result<(), String> {
        SystemMenu.unregister_open_with()
    }
    fn register_types(&self) -> Result<(), String> {
        SystemMenu.register_types()
    }
    fn unregister_types(&self) -> Result<(), String> {
        SystemMenu.unregister_types()
    }
}

fn this_exe() -> String {
    std::env::current_exe().unwrap().display().to_string()
}

fn classes() -> RegKey {
    RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey_with_flags(r"Software\Classes", KEY_ALL_ACCESS)
        .unwrap()
}

fn strings(key: &RegKey, path: &str, found: &mut BTreeMap<(String, String), String>) {
    for name in key.enum_values().map(|value| value.unwrap().0) {
        let value = key.get_value(&name).unwrap_or_default();
        found.insert((path.to_string(), name), value);
    }
    for name in key.enum_keys().map(Result::unwrap) {
        let child = key.open_subkey(&name).unwrap();
        let path = format!(r"{path}\{name}");
        found.insert((path.clone(), "<key>".to_string()), String::new());
        strings(&child, &path, found);
    }
}

fn snapshot() -> BTreeMap<(String, String), String> {
    let mut found = BTreeMap::new();
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    if let Ok(software) = hkcu.open_subkey(r"Software\Classes") {
        strings(&software, "Classes", &mut found);
    }
    found
}

fn install_menu_of(exe: &str) {
    SystemMenu.register_verbs().unwrap();
    SystemMenu.register_open_with().unwrap();
    repoint("", exe);
}

fn repoint(under: &str, exe: &str) {
    let classes = classes();
    for ((path, name), value) in snapshot() {
        if path.contains(under) && value.contains(&this_exe()) {
            classes
                .open_subkey_with_flags(path.strip_prefix(r"Classes\").unwrap(), KEY_ALL_ACCESS)
                .unwrap()
                .set_value(&name, &value.replace(&this_exe(), exe))
                .unwrap();
        }
    }
}

fn names(exe: &str) -> bool {
    snapshot().values().any(|value| value.contains(exe))
}

fn installed_copy(root: &Path) -> String {
    let dir = root.join("Program Files").join("Iqleb");
    std::fs::create_dir_all(&dir).unwrap();
    let exe = dir.join("iqleb-app.exe");
    std::fs::write(&exe, b"").unwrap();
    exe.display().to_string()
}

#[test]
fn a_second_copy_leaves_the_menu_of_an_existing_copy_alone() {
    let root = tempfile::tempdir().unwrap();
    let owner = installed_copy(root.path());
    for signed in [false, true] {
        let _sandbox = HkcuSandbox::new();
        install_menu_of(&owner);
        let before = snapshot();
        let menu = SandboxMenu {
            signed,
            ..SandboxMenu::default()
        };

        heal_menu(&menu, true);
        heal_menu(&menu, false);

        assert!(snapshot() == before, "signed: {signed}");
        assert!(!menu.package_renewed.get(), "signed: {signed}");
    }
}

#[test]
fn a_start_repairs_a_menu_whose_executable_is_gone_or_unreadable() {
    let root = tempfile::tempdir().unwrap();
    let moved = root.path().join("moved away").join("iqleb-app.exe");
    for owner in [moved.display().to_string(), String::new()] {
        let _sandbox = HkcuSandbox::new();
        install_menu_of(&owner);

        heal_menu(&SandboxMenu::default(), false);

        assert!(names(&this_exe()), "{owner:?}");
    }
}

#[test]
fn a_start_repairs_a_menu_split_between_this_copy_and_another() {
    let root = tempfile::tempdir().unwrap();
    let other = installed_copy(root.path());
    let _sandbox = HkcuSandbox::new();
    SystemMenu.register_verbs().unwrap();
    repoint(r"\.parquet\", &other);
    assert!(names(&other));

    heal_menu(&SandboxMenu::default(), false);

    assert!(!names(&other));
}

#[test]
fn a_start_treats_its_own_path_in_another_case_as_its_own() {
    let _sandbox = HkcuSandbox::new();
    let spelled = this_exe().to_uppercase();
    install_menu_of(&spelled);

    heal_menu(&SandboxMenu::default(), false);

    assert!(names(&this_exe()));
    assert!(!names(&format!("\"{spelled}\" convert-silent")));
}

#[test]
fn registering_on_request_takes_the_menu_over() {
    let root = tempfile::tempdir().unwrap();
    let owner = installed_copy(root.path());
    let _sandbox = HkcuSandbox::new();
    install_menu_of(&owner);

    assert_eq!(register_menu(&SandboxMenu::default(), false), 0);

    assert!(names(&format!("\"{}\" convert-silent", this_exe())));
    assert!(!names(&format!("\"{owner}\" convert-silent")));
}

#[test]
fn a_start_on_a_fresh_profile_writes_nothing() {
    let _sandbox = HkcuSandbox::new();

    heal_menu(&SandboxMenu::default(), true);
    heal_menu(&SandboxMenu::default(), false);

    assert!(snapshot().is_empty());
}
