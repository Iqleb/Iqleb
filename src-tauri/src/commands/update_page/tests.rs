use super::*;

#[test]
fn the_address_carries_version_system_and_architecture_in_the_fragment() {
    assert_eq!(
        update_page_url("windows", "x86_64", "0.4.2").as_deref(),
        Some("https://iqleb.github.io/Iqleb/update#v=0.4.2&os=windows-x64")
    );
    assert_eq!(
        update_page_url("linux", "aarch64", "1.0.0-beta.1").as_deref(),
        Some("https://iqleb.github.io/Iqleb/update#v=1.0.0-beta.1&os=linux-arm64")
    );
    assert_eq!(
        update_page_url("macos", "aarch64", "1.0.0").as_deref(),
        Some("https://iqleb.github.io/Iqleb/update#v=1.0.0&os=macos-arm64")
    );
}

#[test]
fn nothing_reaches_the_server() {
    let url = own_update_page_url();
    if let Some(url) = url {
        let (sent, fragment) = url.split_once('#').unwrap();
        assert_eq!(sent, "https://iqleb.github.io/Iqleb/update");
        assert!(fragment.starts_with(&format!("v={}&os=", env!("CARGO_PKG_VERSION"))));
    }
}

#[test]
fn another_system_or_architecture_has_no_address() {
    assert_eq!(update_page_url("freebsd", "x86_64", "1.0.0"), None);
    assert_eq!(update_page_url("linux", "riscv64", "1.0.0"), None);
}

#[test]
fn microsoft_store_install_has_no_update_page_url() {
    assert_eq!(
        update_page_url_for_install(InstallKind::MicrosoftStore, "windows", "x86_64", "0.1.0"),
        None
    );
    for kind in [
        InstallKind::WindowsInstaller,
        InstallKind::WindowsZip,
        InstallKind::Deb,
        InstallKind::Other,
    ] {
        assert_eq!(
            update_page_url_for_install(kind, "windows", "x86_64", "0.1.0").as_deref(),
            Some("https://iqleb.github.io/Iqleb/update#v=0.1.0&os=windows-x64"),
            "{kind:?}"
        );
    }
}

#[test]
fn an_extension_joins_the_fragment() {
    let url = update_page_url("linux", "x86_64", "1.0.0").unwrap();
    assert_eq!(with_extension(url.clone(), None), Some(url.clone()));
    for extension in ["heic", "7z", "abcdefghijklmnop"] {
        assert_eq!(
            with_extension(url.clone(), Some(extension)),
            Some(format!("{url}&ext={extension}"))
        );
    }
}

#[test]
fn anything_but_a_plain_extension_opens_nothing() {
    for extension in [
        "",
        "HEIC",
        "a b",
        "a&v=2",
        "a#b",
        "a/b",
        "tar.gz",
        "123",
        "abcdefghijklmnopq",
        "é",
    ] {
        assert_eq!(
            with_extension("u".to_owned(), Some(extension)),
            None,
            "{extension:?}"
        );
    }
}

#[cfg(target_os = "linux")]
#[test]
fn the_opener_receives_the_whole_address_as_one_argument() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let stub = dir.path().join("opener");
    std::fs::write(
        &stub,
        "#!/bin/sh\n[ \"$#\" = 1 ] && [ \"$1\" = 'https://iqleb.github.io/Iqleb/update#v=1&os=linux-x64' ]\n",
    )
    .unwrap();
    std::fs::set_permissions(&stub, std::fs::Permissions::from_mode(0o755)).unwrap();
    let url = update_page_url("linux", "x86_64", "1").unwrap();
    assert!(open_url_with(stub.as_os_str(), &url).is_ok());
}

#[cfg(target_os = "linux")]
#[test]
fn a_missing_opener_is_an_error() {
    assert!(open_url_with(
        OsStr::new("iqleb-no-such-opener"),
        "https://example.invalid/"
    )
    .is_err());
}
