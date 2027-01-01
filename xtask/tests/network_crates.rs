use std::process::{Command, Stdio};

#[test]
fn no_shipped_package_links_a_network_crate_outside_its_allow_list() {
    let output = Command::new(env!("CARGO_BIN_EXE_xtask"))
        .arg("network-crates")
        .env("CARGO_MANIFEST_DIR", env!("CARGO_MANIFEST_DIR"))
        .stdin(Stdio::null())
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    for package in ["iqleb-cli", "iqleb-core", "iqleb-shell-ext", "iqleb"] {
        assert!(
            stdout.contains(&format!(
                "network-crates: {package}: no network crate outside its allow list"
            )),
            "{stdout}"
        );
    }
}
