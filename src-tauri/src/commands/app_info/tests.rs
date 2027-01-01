use std::io::Read;
use std::path::Path;

use super::*;

fn names(values: &[&str]) -> Vec<String> {
    values.iter().map(|value| (*value).to_owned()).collect()
}

#[test]
fn an_epoch_becomes_its_utc_calendar_date() {
    assert_eq!(release_date("0").as_deref(), Some("1970-01-01"));
    assert_eq!(release_date("86399").as_deref(), Some("1970-01-01"));
    assert_eq!(release_date("86400").as_deref(), Some("1970-01-02"));
    assert_eq!(release_date("951782400").as_deref(), Some("2000-02-29"));
    assert_eq!(release_date("951868800").as_deref(), Some("2000-03-01"));
    assert_eq!(release_date("1814400000").as_deref(), Some("2027-07-01"));
    assert_eq!(release_date("1830297599").as_deref(), Some("2027-12-31"));
    assert_eq!(release_date("1830297600").as_deref(), Some("2028-01-01"));
    assert_eq!(release_date(" 4107542400\n").as_deref(), Some("2100-03-01"));
}

#[test]
fn a_missing_or_non_numeric_epoch_has_no_date() {
    for epoch in ["", " ", "yesterday", "-1", "1.5", "0x10"] {
        assert_eq!(release_date(epoch), None, "{epoch:?}");
    }
}

#[test]
fn a_windows_folder_with_an_uninstaller_is_the_installer() {
    let exe = Path::new("C:/Program Files/Iqleb/iqleb-app.exe");
    assert_eq!(
        install_kind(
            "windows",
            exe,
            &names(&["iqleb-app.exe", "Uninstall.exe", "Iqleb.msix"])
        ),
        InstallKind::WindowsInstaller
    );
}

#[test]
fn a_windows_folder_with_only_the_menu_package_is_the_zip() {
    let exe = Path::new("C:/Tools/Iqleb/iqleb-app.exe");
    assert_eq!(
        install_kind("windows", exe, &names(&["iqleb-app.exe", "Iqleb.MSIX"])),
        InstallKind::WindowsZip
    );
}

#[test]
fn a_windows_folder_with_only_appx_manifest_is_microsoft_store() {
    let exe = Path::new("C:/Program Files/WindowsApps/Iqleb/iqleb-app.exe");
    for manifest in ["AppxManifest.xml", "appxmanifest.xml"] {
        assert_eq!(
            install_kind("windows", exe, &names(&["iqleb-app.exe", manifest])),
            InstallKind::MicrosoftStore
        );
    }
    assert_eq!(
        install_kind(
            "windows",
            exe,
            &names(&["iqleb-app.exe", "Uninstall.exe", "AppxManifest.xml"])
        ),
        InstallKind::WindowsInstaller
    );
    assert_eq!(
        install_kind(
            "windows",
            exe,
            &names(&["iqleb-app.exe", "iqleb-sparse.msix", "AppxManifest.xml"])
        ),
        InstallKind::WindowsZip
    );
    assert_eq!(
        install_kind(
            "linux",
            Path::new("/home/me/iqleb-app"),
            &names(&["AppxManifest.xml"])
        ),
        InstallKind::Other
    );
}

#[test]
fn a_linux_binary_under_usr_bin_is_the_deb() {
    assert_eq!(
        install_kind("linux", Path::new("/usr/bin/iqleb-app"), &[]),
        InstallKind::Deb
    );
}

#[test]
fn every_other_layout_is_other() {
    let bare = names(&["iqleb-app.exe", "uninstall.exe.bak", "notes.msix.txt"]);
    assert_eq!(
        install_kind("windows", Path::new("C:/dev/iqleb-app.exe"), &bare),
        InstallKind::Other
    );
    assert_eq!(
        install_kind("linux", Path::new("/usr/binary/iqleb-app"), &[]),
        InstallKind::Other
    );
    assert_eq!(
        install_kind(
            "linux",
            Path::new("/home/me/iqleb-app"),
            &names(&["uninstall.exe"])
        ),
        InstallKind::Other
    );
    assert_eq!(
        install_kind(
            "macos",
            Path::new("/usr/bin/iqleb-app"),
            &names(&["a.msix"])
        ),
        InstallKind::Other
    );
}

#[test]
fn install_kinds_use_their_wire_names() {
    let wire = |kind| serde_json::to_value::<InstallKind>(kind).unwrap();
    assert_eq!(wire(InstallKind::WindowsInstaller), "windows-installer");
    assert_eq!(wire(InstallKind::WindowsZip), "windows-zip");
    assert_eq!(wire(InstallKind::MicrosoftStore), "microsoft-store");
    assert_eq!(wire(InstallKind::Deb), "deb");
    assert_eq!(wire(InstallKind::Other), "other");
}

#[test]
fn the_distribution_is_the_pretty_name_then_the_name() {
    let both = "NAME=\"Ubuntu\"\nPRETTY_NAME=\"Ubuntu 24.04.1 LTS\"\nID=ubuntu\n";
    assert_eq!(
        distribution_name(both.as_bytes()).as_deref(),
        Some("Ubuntu 24.04.1 LTS")
    );
    assert_eq!(
        distribution_name("ID=arch\nNAME='Arch Linux'\n".as_bytes()).as_deref(),
        Some("Arch Linux")
    );
    assert_eq!(
        distribution_name("NAME=Fedora\r\n".as_bytes()).as_deref(),
        Some("Fedora")
    );
}

#[test]
fn a_file_without_a_usable_name_has_no_distribution() {
    for text in ["", "ID=debian\n", "PRETTY_NAME=\"\"\n", "MY_NAME=x\n"] {
        assert_eq!(distribution_name(text.as_bytes()), None, "{text:?}");
    }
}

#[test]
fn the_distribution_is_bounded_and_free_of_control_characters() {
    let long = format!("PRETTY_NAME=\"{}\"\n", "x".repeat(500));
    assert_eq!(
        distribution_name(long.as_bytes()).unwrap().chars().count(),
        MAX_DISTRIBUTION_CHARS
    );
    assert_eq!(
        distribution_name("NAME=\"De\u{7}bi\u{1b}an\"\n".as_bytes()).as_deref(),
        Some("Debian")
    );
}

struct Endless {
    served: u64,
}

impl Read for Endless {
    fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
        buffer.fill(b'#');
        self.served += buffer.len() as u64;
        Ok(buffer.len())
    }
}

#[test]
fn an_oversized_os_release_is_read_only_up_to_the_bound() {
    let mut endless = Endless { served: 0 };
    assert_eq!(distribution_name(&mut endless), None);
    assert_eq!(endless.served, OS_RELEASE_LIMIT);

    let mut padded = vec![b'#'; OS_RELEASE_LIMIT as usize];
    padded.extend_from_slice(b"\nNAME=Late\n");
    assert_eq!(distribution_name(padded.as_slice()), None);
}

#[test]
fn an_absent_or_blank_build_value_is_absent() {
    assert_eq!(build_fact(None), None);
    assert_eq!(build_fact(Some("")), None);
    assert_eq!(build_fact(Some("  ")), None);
    assert_eq!(build_fact(Some(" Iqleb project ")), Some("Iqleb project"));
}

#[test]
fn architectures_use_their_download_names() {
    assert_eq!(arch_name("x86_64"), "x64");
    assert_eq!(arch_name("aarch64"), "arm64");
    assert_eq!(arch_name("riscv64"), "riscv64");
}

#[test]
fn app_info_reports_this_build() {
    let info = serde_json::to_value(app_info()).unwrap();
    assert_eq!(info["version"], env!("CARGO_PKG_VERSION"));
    assert_eq!(info["platform"], std::env::consts::OS);
    assert_eq!(info["arch"], arch_name(std::env::consts::ARCH));
    assert!(info["installKind"].is_string());
    assert!(info["cliInstalled"].is_boolean());
    assert_eq!(
        info.get("publisher").is_some(),
        build_fact(option_env!("IQLEB_SIGNED_PUBLISHER")).is_some()
    );
    if let Some(date) = info.get("releaseDate") {
        assert_eq!(date.as_str().unwrap().len(), 10);
    }
}

#[test]
fn the_command_line_tool_counts_as_installed_beside_the_app() {
    assert!(cli_installed(
        "windows",
        &names(&["iqleb-app.exe", "IQLEB.EXE"]),
        false
    ));
    assert!(cli_installed(
        "windows",
        &names(&["iqleb-app.exe", "iqleb.exe", "AppxManifest.xml"]),
        false
    ));
    assert!(!cli_installed(
        "windows",
        &names(&["iqleb-app.exe", "iqleb"]),
        true
    ));
    assert!(cli_installed(
        "linux",
        &names(&["iqleb-app", "iqleb"]),
        false
    ));
    assert!(cli_installed("linux", &names(&["iqleb-app"]), true));
    assert!(!cli_installed(
        "linux",
        &names(&["iqleb-app", "iqleb.exe"]),
        false
    ));
}

#[test]
fn microsoft_store_app_info_omits_update_page_url() {
    let store = serde_json::to_value(app_info_with(
        InstallKind::MicrosoftStore,
        "windows",
        "x86_64",
        &names(&["iqleb-app.exe", "iqleb.exe", "AppxManifest.xml"]),
        false,
        None,
        None,
    ))
    .unwrap();
    assert_eq!(store["installKind"], "microsoft-store");
    assert_eq!(store.get("updatePageUrl"), None);

    let installer = serde_json::to_value(app_info_with(
        InstallKind::WindowsInstaller,
        "windows",
        "x86_64",
        &names(&["iqleb-app.exe", "iqleb.exe", "uninstall.exe"]),
        false,
        None,
        None,
    ))
    .unwrap();
    assert_eq!(installer["installKind"], "windows-installer");
    assert_eq!(
        installer.get("updatePageUrl").and_then(|v| v.as_str()),
        Some(
            format!(
                "https://iqleb.github.io/Iqleb/update#v={}&os=windows-x64",
                env!("CARGO_PKG_VERSION")
            )
            .as_str()
        )
    );
}

#[test]
fn the_bundled_mac_tool_is_not_one_the_person_can_call() {
    assert!(!cli_installed(
        "macos",
        &names(&["iqleb-app", "iqleb"]),
        false
    ));
}
