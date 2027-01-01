#![cfg(windows)]

use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

fn system32() -> PathBuf {
    PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join("System32")
}

fn copy_script(checkout: &Path, script: &str) -> PathBuf {
    let scripts = checkout.join("scripts").join("windows");
    fs::create_dir_all(&scripts).unwrap();
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../scripts/windows");
    fs::copy(source.join(script), scripts.join(script)).unwrap();
    scripts.join(script)
}

fn run(script: &Path, params: &[(&str, &Path)]) -> String {
    let system32 = system32();
    let elsewhere = tempfile::tempdir().unwrap();
    let output = Command::new(system32.join(r"WindowsPowerShell\v1.0\powershell.exe"))
        .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"])
        .arg(script)
        .args(
            params
                .iter()
                .flat_map(|(name, value)| [OsStr::new(name), value.as_os_str()]),
        )
        .env("PATH", &system32)
        .current_dir(elsewhere.path())
        .stdin(Stdio::null())
        .output()
        .expect("run powershell.exe");
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    text.replace(['\r', '\n'], "")
}

#[test]
fn register_and_unregister_find_the_executable_in_a_stage_dir_with_brackets() {
    let root = tempfile::tempdir().unwrap();
    let stage = root.path().join("bracket [dev]");
    fs::create_dir_all(&stage).unwrap();
    fs::copy(system32().join("where.exe"), stage.join("iqleb-app.exe")).unwrap();
    for script in ["register.ps1", "unregister.ps1"] {
        let checkout = tempfile::tempdir().unwrap();
        let text = run(
            &copy_script(checkout.path(), script),
            &[("-StageDir", &stage)],
        );
        assert!(!text.contains("Not found"), "{script}: {text}");
        assert!(text.contains("exited with code 1"), "{script}: {text}");
    }
}

#[test]
fn build_and_package_finds_the_certificate_in_a_dir_with_brackets() {
    let root = tempfile::tempdir().unwrap();
    let certs = root.path().join("cert [dev]");
    fs::create_dir_all(&certs).unwrap();
    let pfx = certs.join("iqleb-dev.pfx");
    fs::write(&pfx, b"").unwrap();
    let checkout = tempfile::tempdir().unwrap();
    let text = run(
        &copy_script(checkout.path(), "build-and-package.ps1"),
        &[("-PfxPath", &pfx), ("-StageDir", root.path())],
    );
    assert!(!text.contains("Certificate not found"), "{text}");
}

#[test]
fn build_and_package_runs_from_a_checkout_with_brackets() {
    let root = tempfile::tempdir().unwrap();
    let checkout = root.path().join("[iqleb]");
    let script = copy_script(&checkout, "build-and-package.ps1");
    let missing = root.path().join("missing.pfx");
    let text = run(
        &script,
        &[("-PfxPath", &missing), ("-StageDir", root.path())],
    );
    assert!(text.contains("Certificate not found"), "{text}");
}
