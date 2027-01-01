#![cfg(windows)]

use std::fs;
use std::path::Path;
use std::process::{Command, Stdio};

fn run_without_arguments(script: &str) -> String {
    let repo = tempfile::tempdir().unwrap();
    let long = repo.path().canonicalize().unwrap();
    let root = long.to_str().unwrap().trim_start_matches(r"\\?\");
    let scripts = Path::new(root).join("scripts").join("windows");
    fs::create_dir_all(&scripts).unwrap();
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../scripts/windows");
    fs::copy(source.join(script), scripts.join(script)).unwrap();
    let elsewhere = tempfile::tempdir().unwrap();
    let output = Command::new("powershell.exe")
        .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"])
        .arg(scripts.join(script))
        .current_dir(elsewhere.path())
        .stdin(Stdio::null())
        .output()
        .expect("run powershell.exe");
    assert!(!output.status.success());
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    text.replace(['\r', '\n'], "").replace(root, "<repo>")
}

#[test]
fn stage_dir_default_resolves_next_to_the_script_under_file_invocation() {
    for script in ["register.ps1", "unregister.ps1"] {
        let text = run_without_arguments(script);
        assert!(
            text.contains(
                r"Not found: <repo>\scripts\windows\..\..\dist\iqleb-win11-dev\iqleb-app.exe"
            ),
            "{script}: {text}"
        );
    }
}

#[test]
fn pfx_default_resolves_next_to_the_script_under_file_invocation() {
    let text = run_without_arguments("build-and-package.ps1");
    assert!(
        text.contains(
            r"Certificate not found at '<repo>\scripts\windows\..\..\dev-cert\iqleb-dev.pfx'"
        ),
        "{text}"
    );
}
