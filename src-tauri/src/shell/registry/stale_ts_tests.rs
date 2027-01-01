use super::tests::HkcuSandbox;
use super::*;
use iqleb_formats::SHELL_EXCLUDED_EXTENSIONS;

fn seed_stale_verbs(hkcu: &RegKey) {
    for ext in SHELL_EXCLUDED_EXTENSIONS {
        let (shell, _) = hkcu
            .create_subkey(shell_key_path(ext))
            .expect("seed excluded extension shell key");
        shell
            .create_subkey("ConvertWithIqleb")
            .expect("seed stale Iqleb verb");
    }
}

fn assert_stale_verbs_gone(hkcu: &RegKey) {
    for ext in SHELL_EXCLUDED_EXTENSIONS {
        assert!(
            hkcu.open_subkey(base_key_path(ext)).is_err(),
            ".{ext} verb left by an earlier build must be removed"
        );
    }
}

#[test]
fn register_removes_stale_verbs_under_excluded_extensions() {
    let _sandbox = HkcuSandbox::new();
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    seed_stale_verbs(&hkcu);

    register().expect("register should succeed");

    assert_stale_verbs_gone(&hkcu);
}

#[test]
fn unregister_removes_stale_verbs_under_excluded_extensions() {
    let _sandbox = HkcuSandbox::new();
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    seed_stale_verbs(&hkcu);

    unregister().expect("unregister should succeed");

    assert_stale_verbs_gone(&hkcu);
}
