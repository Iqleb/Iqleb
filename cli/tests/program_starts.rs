use std::process::Command;

#[test]
fn the_program_prints_its_name_and_version() {
    let output = Command::new(env!("CARGO_BIN_EXE_iqleb"))
        .arg("--version")
        .output()
        .unwrap();
    assert!(output.status.success());
    assert_eq!(
        String::from_utf8_lossy(&output.stdout).trim(),
        concat!("iqleb ", env!("CARGO_PKG_VERSION"))
    );
}
