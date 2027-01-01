use crate::fuzz_smoke::tools::{
    missing_runtime_message, missing_tools_message, INSTALL_CARGO_FUZZ, INSTALL_NIGHTLY,
    SANITIZER_RUNTIME,
};

#[test]
fn a_target_windows_cannot_start_names_the_library_and_where_it_is_installed() {
    let output = "error: process didn't exit successfully: `detect_format.exe` \
                  (exit code: 0xc0000135, STATUS_DLL_NOT_FOUND)";
    let message = missing_runtime_message("detect_format", output).unwrap();
    assert!(message.starts_with("detect_format was built"), "{message}");
    assert!(message.contains(SANITIZER_RUNTIME), "{message}");
    assert!(message.contains("Hostx64"), "{message}");
    assert!(message.contains("PATH"), "{message}");
    assert_eq!(
        missing_runtime_message("detect_format", "error: could not compile"),
        None
    );
}

#[test]
fn the_status_code_alone_is_recognised_in_either_case() {
    for output in ["(exit code: 0xc0000135)", "(exit code: 0xC0000135)"] {
        assert!(missing_runtime_message("detect_format", output).is_some());
    }
}

#[test]
fn nothing_is_said_when_both_tools_exist() {
    assert_eq!(missing_tools_message(true, true), None);
}

#[test]
fn only_the_missing_tool_gets_an_install_line() {
    let nightly = missing_tools_message(false, true).unwrap();
    assert!(nightly.contains(INSTALL_NIGHTLY) && !nightly.contains(INSTALL_CARGO_FUZZ));
    let fuzz = missing_tools_message(true, false).unwrap();
    assert!(fuzz.contains(INSTALL_CARGO_FUZZ) && !fuzz.contains(INSTALL_NIGHTLY));
}

#[test]
fn both_lines_are_printed_when_both_are_missing() {
    let both = missing_tools_message(false, false).unwrap();
    assert!(both.contains(INSTALL_NIGHTLY) && both.contains(INSTALL_CARGO_FUZZ));
    assert!(both.contains("not product dependencies"));
}
