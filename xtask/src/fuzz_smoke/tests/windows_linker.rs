use std::ffi::OsStr;
use std::process::{Command, Stdio};

use crate::fuzz_smoke::tools::{fuzz_command, linker_hint, windows_linker, WINDOWS_LINKER};

#[test]
fn the_msvc_linker_is_used_unless_the_user_chose_one() {
    assert_eq!(windows_linker(None), "link.exe");
    assert_eq!(windows_linker(Some("lld-link.exe".into())), "lld-link.exe");
}

#[test]
fn every_fuzz_command_names_a_windows_linker() {
    let expected = windows_linker(std::env::var_os(WINDOWS_LINKER));
    let command = fuzz_command("cargo");
    let linker = command
        .get_envs()
        .find(|(key, _)| *key == OsStr::new(WINDOWS_LINKER))
        .and_then(|(_, value)| value);
    assert_eq!(linker, Some(expected.as_os_str()));
}

#[test]
fn a_linker_set_in_the_environment_reaches_the_fuzz_command() {
    let output = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "fuzz_smoke::tests::windows_linker::every_fuzz_command_names_a_windows_linker",
        ])
        .env(WINDOWS_LINKER, "chosen-linker.exe")
        .stdin(Stdio::null())
        .output()
        .unwrap();
    let printed = String::from_utf8_lossy(&output.stdout);
    assert!(output.status.success(), "{printed}");
    assert!(printed.contains("1 passed"), "{printed}");
}

#[test]
fn cargo_prints_its_errors_without_colour_codes() {
    let command = fuzz_command("cargo");
    let colour = command
        .get_envs()
        .find(|(key, _)| *key == OsStr::new("CARGO_TERM_COLOR"))
        .and_then(|(_, value)| value);
    assert_eq!(colour, Some(OsStr::new("never")));
}

#[test]
fn the_direct_build_command_names_the_linker_on_windows_only() {
    assert_eq!(
        linker_hint(true),
        " with CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_LINKER set to link.exe"
    );
    assert_eq!(linker_hint(false), "");
}
