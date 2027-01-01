use std::ffi::OsStr;

use crate::fuzz_smoke::tools::fuzz_command;

#[test]
fn every_fuzz_command_forbids_rustup_from_installing_a_toolchain() {
    let command = fuzz_command("cargo");
    let auto_install = command
        .get_envs()
        .find(|(key, _)| *key == OsStr::new("RUSTUP_AUTO_INSTALL"))
        .and_then(|(_, value)| value);
    assert_eq!(auto_install, Some(OsStr::new("0")));
}
