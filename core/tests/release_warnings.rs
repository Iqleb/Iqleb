use std::process::Command;

#[test]
fn release_library_compiles_without_warnings() {
    let output = Command::new(std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into()))
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .args([
            "check",
            "--release",
            "--lib",
            "--locked",
            "--quiet",
            "-p",
            "iqleb-core",
        ])
        .output()
        .unwrap();
    let log = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{log}");
    assert!(log.is_empty(), "{log}");
}
