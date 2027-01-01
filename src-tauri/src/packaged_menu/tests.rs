use super::*;

#[test]
fn win11_threshold_is_build_22000() {
    assert_eq!(WIN11_MIN_BUILD, 22000);
}

#[test]
fn registration_requires_the_handler_dll_and_the_sparse_package_next_to_the_exe() {
    let files = [identity::SHELL_EXT_DLL_FILE, identity::SPARSE_PACKAGE_FILE];
    for (missing, present) in [(files[0], files[1]), (files[1], files[0])] {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join(present), b"").unwrap();
        let error = require_install_files_in(dir.path()).unwrap_err();
        assert!(error.message().contains(missing), "{missing}");
        std::fs::write(dir.path().join(missing), b"").unwrap();
        require_install_files_in(dir.path()).unwrap();
    }
}

#[test]
fn only_an_identity_or_location_conflict_replaces_the_registered_package() {
    let error = |code: u32| windows::core::Error::from_hresult(HRESULT(code as i32));
    for code in [0x80073CFB, 0x80073D0B] {
        assert!(is_replaceable_conflict(&error(code)), "{code:#x}");
    }
    for code in [0x80070002, 0x80073CF9, 0x80004005, 0x800B0100] {
        assert!(!is_replaceable_conflict(&error(code)), "{code:#x}");
    }
}

#[test]
fn full_package_dir_requires_manifest_without_sparse_package() {
    let manifest_only = tempfile::tempdir().unwrap();
    std::fs::write(manifest_only.path().join("AppxManifest.xml"), b"").unwrap();
    assert!(is_full_package_dir(manifest_only.path()));

    let both = tempfile::tempdir().unwrap();
    std::fs::write(both.path().join("AppxManifest.xml"), b"").unwrap();
    std::fs::write(both.path().join(identity::SPARSE_PACKAGE_FILE), b"").unwrap();
    assert!(!is_full_package_dir(both.path()));

    let sparse_only = tempfile::tempdir().unwrap();
    std::fs::write(sparse_only.path().join(identity::SPARSE_PACKAGE_FILE), b"").unwrap();
    assert!(!is_full_package_dir(sparse_only.path()));

    let empty = tempfile::tempdir().unwrap();
    assert!(!is_full_package_dir(empty.path()));
}

#[test]
fn another_copy_is_an_existing_executable_that_is_not_this_one() {
    let dir = tempfile::tempdir().unwrap();
    let other = dir.path().join("a copy with spaces.exe");
    assert!(!is_another_copy(&other));
    std::fs::write(&other, b"").unwrap();
    assert!(is_another_copy(&other));

    let own = std::env::current_exe().unwrap().display().to_string();
    assert!(!is_another_copy(Path::new(&own)));
    assert!(!is_another_copy(Path::new(&own.to_uppercase())));
    assert!(!is_another_copy(Path::new("")));
}
