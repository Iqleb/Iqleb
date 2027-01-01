use std::process::Command;

use super::super::coverage::write_wrapper;

#[test]
fn the_compiler_wrapper_keeps_the_variable_of_a_hyphenated_program() {
    let folder = tempfile::tempdir().unwrap();
    let wrapper = write_wrapper(folder.path()).unwrap();

    let seen = Command::new(wrapper)
        .args(["bash", "-c", "printenv CARGO_BIN_EXE_a-b"])
        .env("CARGO_BIN_EXE_a-b", "kept")
        .output()
        .unwrap();

    assert_eq!(String::from_utf8_lossy(&seen.stdout), "kept\n");
}
