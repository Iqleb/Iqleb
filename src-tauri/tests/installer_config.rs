use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use serde_json::Value;

fn path(file: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join(file)
}

fn read(file: &str) -> String {
    std::fs::read_to_string(path(file)).unwrap()
}

fn json(file: &str) -> Value {
    serde_json::from_str(&read(file)).unwrap()
}

fn nsis() -> Value {
    json("tauri.windows.conf.json")["bundle"]["windows"]["nsis"].clone()
}

#[test]
fn windows_builds_exactly_the_nsis_installer() {
    let windows = json("tauri.windows.conf.json");
    assert_eq!(windows["bundle"]["targets"], serde_json::json!(["nsis"]));
    assert!(json("tauri.linux.conf.json")["bundle"]["targets"].is_null());
}

#[test]
fn the_installer_never_installs_webview2() {
    let base = json("tauri.conf.json");
    assert_eq!(
        base["bundle"]["windows"]["webviewInstallMode"]["type"],
        "skip"
    );
    assert!(json("tauri.windows.conf.json")["bundle"]["windows"]["webviewInstallMode"].is_null());
}

#[test]
fn the_installer_installs_for_the_current_user_only() {
    assert_eq!(nsis()["installMode"], "currentUser");
}

#[test]
fn the_installer_offers_the_four_app_languages() {
    assert_eq!(
        nsis()["languages"],
        serde_json::json!(["English", "Arabic", "Spanish", "French"])
    );
    assert_eq!(nsis()["displayLanguageSelector"], true);
}

#[test]
fn the_installer_and_uninstaller_show_the_app_icon() {
    for key in ["installerIcon", "uninstallerIcon"] {
        assert_eq!(nsis()[key], "icons/icon.ico", "{key}");
    }
    assert!(path("icons/icon.ico").is_file());
}

#[test]
fn the_copyright_line_is_that_of_the_licence() {
    let copyright = json("tauri.conf.json")["bundle"]["copyright"].clone();
    let licence = include_str!("../../LICENSE");
    assert!(licence.lines().any(|line| line == copyright));
}

#[test]
fn the_installed_exe_keeps_the_name_the_shell_extension_starts() {
    assert_eq!(
        json("tauri.windows.conf.json")["mainBinaryName"],
        "iqleb-app"
    );
}

#[test]
fn the_installer_places_every_shipped_file_beside_the_exe() {
    let resources = json("windows/installer.conf.json")["bundle"]["resources"].clone();
    let targets: BTreeSet<&str> = resources
        .as_object()
        .unwrap()
        .values()
        .map(|target| target.as_str().unwrap())
        .collect();
    assert_eq!(
        targets,
        BTreeSet::from([
            "iqleb.exe",
            "iqleb_shell_ext.dll",
            "iqleb-sparse.msix",
            "Assets/StoreLogo.png",
            "Assets/Square150x150Logo.png",
            "Assets/Square44x44Logo.png",
            "LICENSE",
            "THIRD-PARTY-NOTICES.md",
        ])
    );
    for (source, target) in resources.as_object().unwrap() {
        assert!(
            source.ends_with(&format!("/installer-files/{}", target.as_str().unwrap())),
            "{source} -> {target}"
        );
    }
}

fn hook(name: &str) -> String {
    let hooks = read("windows/hooks.nsh");
    let start = hooks
        .find(&format!("!macro {name}\n"))
        .unwrap_or_else(|| panic!("no {name} in hooks.nsh"));
    let body = &hooks[start..];
    body[..body.find("!macroend").unwrap()].to_string()
}

#[test]
fn the_hooks_register_after_install() {
    assert_eq!(nsis()["installerHooks"], "windows/hooks.nsh");
    assert!(hook("NSIS_HOOK_POSTINSTALL").contains("iqleb-app.exe\" register-context-menu"));
}

#[test]
fn the_hooks_add_the_folder_to_the_path_and_remove_it_except_during_an_update() {
    assert!(hook("NSIS_HOOK_POSTINSTALL").contains("iqleb-app.exe\" add-to-path"));
    let uninstall = hook("NSIS_HOOK_PREUNINSTALL");
    let removal = uninstall.find("iqleb-app.exe\" remove-from-path").unwrap();
    assert!(uninstall[..removal]
        .trim_end()
        .ends_with("${If} $UpdateMode <> 1\n    !insertmacro RunWithRetries '\"$INSTDIR\\"));
}

#[test]
fn the_uninstaller_repeats_a_command_of_the_app_until_it_succeeds_or_the_app_is_gone() {
    assert_eq!(
        hook("RunWithRetries command"),
        r#"!macro RunWithRetries command
  ${For} $1 1 10
    nsExec::ExecToLog '${command}'
    Pop $0
    ${If} $0 == 0
    ${OrIfNot} ${FileExists} "$INSTDIR\iqleb-app.exe"
      ${Break}
    ${EndIf}
    Sleep 500
  ${Next}
  ${If} $0 != 0
    DetailPrint '${command} exited with $0.'
  ${EndIf}
"#
    );
}

#[test]
fn the_uninstaller_stops_before_any_other_change_while_the_menu_stays() {
    let stop = r#"  !insertmacro RunWithRetries '"$INSTDIR\iqleb-app.exe" unregister-context-menu'
  ${If} $0 != 0
  ${AndIf} ${FileExists} "$INSTDIR\iqleb-app.exe"
  ${AndIf} $UpdateMode <> 1
    ${If} ${Silent}
    ${OrIf} $EXEDIR != $INSTDIR
      Abort "$(unableToUninstall)"
    ${EndIf}
  ${EndIf}
"#;
    let uninstall = hook("NSIS_HOOK_PREUNINSTALL");
    let before = uninstall.split(stop).next().unwrap();
    assert!(before.len() < uninstall.len());
    assert!(!before.contains("Delete") && !before.contains("remove-from-path"));
}

#[test]
fn a_path_entry_that_stays_is_named_and_does_not_stop_the_uninstaller() {
    let uninstall = hook("NSIS_HOOK_PREUNINSTALL");
    let removal = r#"    !insertmacro RunWithRetries '"$INSTDIR\iqleb-app.exe" remove-from-path'
    ${If} $0 != 0
      DetailPrint "Remove $INSTDIR from your PATH by hand."
    ${EndIf}
"#;
    assert!(!uninstall.split_once(removal).unwrap().1.contains("Abort"));
}

#[test]
fn the_uninstaller_checks_for_a_running_app_before_it_changes_anything() {
    let check = r#"!macro NSIS_HOOK_PREUNINSTALL
  nsis_tauri_utils::FindProcess "${MAINBINARYNAME}.exe"
  Pop $0
  ${If} $0 <> 0
    System::Call 'kernel32::CreateFileW(w "$INSTDIR\iqleb-app.exe", i 0x10000, i 7, p 0, i 3, i 0, p 0) i .r0'
    System::Call 'kernel32::CloseHandle(i r0)'
  ${EndIf}
  ${If} $0 = 0
  ${OrIf} $0 = -1
    !insertmacro CheckIfAppIsRunning "$INSTDIR\${MAINBINARYNAME}.exe" "${PRODUCTNAME}"
  ${EndIf}
"#;
    assert!(hook("NSIS_HOOK_PREUNINSTALL").starts_with(check));
}

#[test]
fn the_uninstaller_deletes_the_app_before_the_template_asks_who_has_it_open() {
    let uninstall = hook("NSIS_HOOK_PREUNINSTALL");
    let last_run = uninstall.find("iqleb-app.exe\" remove-from-path").unwrap();
    assert!(uninstall[last_run..]
        .contains(r#"!insertmacro DeleteWithRetries "$INSTDIR\iqleb-app.exe""#));
}

#[test]
fn a_file_that_cannot_be_deleted_is_tried_again_until_it_is_gone() {
    assert_eq!(
        hook("DeleteWithRetries file"),
        r#"!macro DeleteWithRetries file
  ${For} $1 1 10
    Delete "${file}"
    ${IfNot} ${FileExists} "${file}"
      ${Break}
    ${EndIf}
    Sleep 500
  ${Next}
"#
    );
}

#[test]
fn the_uninstaller_schedules_the_dll_only_when_the_retries_failed_and_no_update_follows() {
    let deletions = r#"  !insertmacro DeleteWithRetries "$INSTDIR\iqleb-app.exe"
  !insertmacro DeleteWithRetries "$INSTDIR\iqleb_shell_ext.dll"
  ${If} ${FileExists} "$INSTDIR\iqleb_shell_ext.dll"
  ${AndIf} $UpdateMode <> 1
    ${If} ${Silent}
    ${OrIf} $EXEDIR != $INSTDIR
      System::Call 'kernel32::MoveFileExW(w "$INSTDIR\iqleb_shell_ext.dll", p 0, i 4) i .r1'
"#;
    assert!(hook("NSIS_HOOK_PREUNINSTALL").contains(deletions));
}

#[test]
fn the_uninstaller_schedules_no_reboot_deletion_during_a_visible_in_place_upgrade() {
    let post = r#"!macro NSIS_HOOK_POSTUNINSTALL
  ${If} $UpdateMode <> 1
    ${If} ${Silent}
    ${OrIf} $EXEDIR != $INSTDIR
      RMDir /REBOOTOK "$INSTDIR"
    ${EndIf}
  ${EndIf}
"#;
    assert_eq!(
        hook("NSIS_HOOK_POSTUNINSTALL"),
        post,
        "RMDir /REBOOTOK must be skipped when running visibly in place ($EXEDIR == $INSTDIR)"
    );
}

#[test]
fn the_installer_deletes_an_older_app_before_the_template_asks_who_has_it_open() {
    assert_eq!(
        hook("DeleteAppAtOnce"),
        r#"!macro DeleteAppAtOnce
  System::Call 'kernel32::CreateFileW(w "$INSTDIR\iqleb-app.exe", i 0x10000, i 7, p 0, i 3, i 0, p 0) i .r0'
  System::Call 'kernel32::SetFileInformationByHandle(i r0, i 21, *i 3, i 4)'
  System::Call 'kernel32::CloseHandle(i r0)'
"#
    );
}

#[test]
fn the_installer_closes_a_running_app_and_deletes_its_file_before_the_new_one_is_copied() {
    assert_eq!(
        hook("NSIS_HOOK_PREINSTALL"),
        r#"!macro NSIS_HOOK_PREINSTALL
  !insertmacro DeleteAppAtOnce
  ${If} ${FileExists} "$INSTDIR\iqleb-app.exe"
    !insertmacro CheckIfAppIsRunning "$INSTDIR\${MAINBINARYNAME}.exe" "${PRODUCTNAME}"
    ${For} $1 1 10
      !insertmacro DeleteAppAtOnce
      ${IfNot} ${FileExists} "$INSTDIR\iqleb-app.exe"
        ${Break}
      ${EndIf}
      Sleep 500
    ${Next}
  ${EndIf}
"#
    );
}

#[test]
fn a_failed_registration_does_not_abort_the_install() {
    let install = hook("NSIS_HOOK_POSTINSTALL");
    assert!(!install.contains("Abort"));
    assert!(!install.contains("Quit"));
    assert!(install.contains("DetailPrint"));
}

#[test]
fn the_details_of_a_failed_registration_say_how_to_get_the_menu() {
    let install = hook("NSIS_HOOK_POSTINSTALL");
    assert!(install.contains(
        "exited with $0; if Convert with Iqleb is missing from the menu after the next start of Iqleb, run this installer again.\""
    ));
}

#[test]
fn the_hooks_touch_neither_the_registry_nor_the_network() {
    let hooks = read("windows/hooks.nsh");
    for banned in [
        "WriteReg",
        "DeleteReg",
        "Add-AppxPackage",
        "http:",
        "https:",
        "NSISdl",
        "inetc",
    ] {
        assert!(!hooks.contains(banned), "hooks.nsh contains {banned}");
    }
}

#[test]
fn the_desktop_shortcut_is_made_only_when_the_user_ticks_it() {
    assert!(read("windows/hooks.nsh").starts_with("!define MUI_FINISHPAGE_SHOWREADME_NOTCHECKED\n"));
    let install = hook("NSIS_HOOK_POSTINSTALL");
    assert!(install.contains("${If} ${Silent}"));
    assert!(install.contains(r#"Delete "$DESKTOP\${PRODUCTNAME}.lnk""#));
}

#[test]
fn the_uninstaller_reports_whether_the_dll_deletion_was_scheduled() {
    let uninstall = hook("NSIS_HOOK_PREUNINSTALL");
    assert!(!uninstall.contains("/REBOOTOK"));
    let call = &uninstall[uninstall.find("MoveFileExW").unwrap()..];
    let (failed, scheduled) = call[call.find("${If} $1 = 0").unwrap()..]
        .split_once("${Else}")
        .unwrap();
    assert!(failed.contains("could not be scheduled"));
    assert!(scheduled.contains("SetRebootFlag true"));
    assert!(scheduled.contains("deletes it at the next restart"));
}
