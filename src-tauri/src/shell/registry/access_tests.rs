use super::tests::HkcuSandbox;
use super::*;
use windows_sys::Win32::Security::{
    InitializeSecurityDescriptor, SetSecurityDescriptorDacl, ACL, DACL_SECURITY_INFORMATION,
    SECURITY_DESCRIPTOR,
};
use windows_sys::Win32::System::Registry::RegSetKeySecurity;
use winreg::enums::KEY_ALL_ACCESS;

struct ClosedKey(RegKey);

impl ClosedKey {
    fn new(path: &str) -> Self {
        let key = RegKey::predef(HKEY_CURRENT_USER)
            .open_subkey_with_flags(path, KEY_ALL_ACCESS)
            .unwrap();
        let nobody = ACL {
            AclRevision: 2,
            AclSize: size_of::<ACL>() as u16,
            ..Default::default()
        };
        set_access(&key, &nobody);
        Self(key)
    }
}

impl Drop for ClosedKey {
    fn drop(&mut self) {
        set_access(&self.0, std::ptr::null());
    }
}

fn set_access(key: &RegKey, acl: *const ACL) {
    let mut descriptor = SECURITY_DESCRIPTOR::default();
    let descriptor = (&raw mut descriptor).cast();
    let status = unsafe {
        InitializeSecurityDescriptor(descriptor, 1);
        SetSecurityDescriptorDacl(descriptor, 1, acl, 0);
        RegSetKeySecurity(key.raw_handle() as _, DACL_SECURITY_INFORMATION, descriptor)
    };
    assert_eq!(status, 0);
}

fn entries() -> Vec<&'static str> {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    shell_input_extensions()
        .chain(COMPRESSION_EXTENSIONS.iter().copied())
        .filter(|ext| hkcu.open_subkey(base_key_path(ext)).is_ok())
        .collect()
}

#[test]
fn unregister_succeeds_only_when_no_entry_stays() {
    for path in [
        r"Software\Classes\SystemFileAssociations".to_string(),
        ext_key_path("csv"),
        shell_key_path("csv"),
        base_key_path("csv"),
    ] {
        let _sandbox = HkcuSandbox::new();
        register().unwrap();
        let closed = ClosedKey::new(&path);
        let outcome = unregister();
        drop(closed);
        assert_eq!(outcome.is_ok(), entries().is_empty(), "{path} is closed");
    }
}

#[test]
fn one_entry_that_cannot_be_deleted_does_not_keep_the_others() {
    let _sandbox = HkcuSandbox::new();
    register().unwrap();
    let closed = ClosedKey::new(&base_key_path("csv"));
    assert!(unregister().is_err());
    drop(closed);
    assert_eq!(entries(), ["csv"]);
}

#[test]
fn a_key_of_another_program_is_neither_a_failure_nor_removed() {
    let _sandbox = HkcuSandbox::new();
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    hkcu.create_subkey(shell_key_path("csv")).unwrap();
    let closed = ClosedKey::new(&ext_key_path("csv"));
    assert_eq!(unregister().unwrap(), 0);
    drop(closed);
    assert!(hkcu.open_subkey(shell_key_path("csv")).is_ok());
}
