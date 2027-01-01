use std::path::Path;
use std::process::{Command, Output, Stdio};

use crate::common::{stderr, write};

fn check(layout: &str, dir: &Path) -> Output {
    Command::new(env!("CARGO_BIN_EXE_xtask"))
        .args(["check-release-layout", "--layout", layout, "--dir"])
        .arg(dir)
        .stdin(Stdio::null())
        .output()
        .unwrap()
}

#[test]
fn a_complete_layout_passes() {
    let dir = tempfile::tempdir().unwrap();
    write(&dir.path().join("LICENSE"), "licence");
    write(&dir.path().join("THIRD-PARTY-NOTICES.md"), "notices");
    assert!(check("windows-zip", dir.path()).status.success());
    assert!(check("cli-tarball", dir.path()).status.success());
}

#[test]
fn an_incomplete_layout_fails_naming_each_missing_file() {
    let dir = tempfile::tempdir().unwrap();
    write(&dir.path().join("iqleb"), "binary");
    let output = check("cli-tarball", dir.path());
    assert!(!output.status.success());
    let message = stderr(&output);
    assert!(message.contains("LICENSE"), "{message}");
    assert!(message.contains("THIRD-PARTY-NOTICES.md"), "{message}");
}

#[test]
fn an_empty_notice_file_counts_as_missing() {
    let dir = tempfile::tempdir().unwrap();
    write(&dir.path().join("LICENSE"), "licence");
    write(&dir.path().join("THIRD-PARTY-NOTICES.md"), "");
    let output = check("windows-zip", dir.path());
    assert!(!output.status.success());
    assert!(stderr(&output).contains("THIRD-PARTY-NOTICES.md"));
}

const DEB_PATHS: [&str; 16] = [
    "usr/share/doc/iqleb/THIRD-PARTY-NOTICES.md",
    "usr/bin/iqleb-app",
    "usr/bin/iqleb",
    "usr/share/man/man1/iqleb.1",
    "usr/share/man/man1/iqleb-convert.1",
    "usr/share/man/man1/iqleb-inspect.1",
    "usr/share/man/man1/iqleb-formats.1",
    "usr/share/man/man1/iqleb-addons.1",
    "usr/share/man/man1/iqleb-help.1",
    "usr/share/bash-completion/completions/iqleb",
    "usr/share/zsh/vendor-completions/_iqleb",
    "usr/share/fish/vendor_completions.d/iqleb.fish",
    "usr/share/applications/Iqleb.desktop",
    "usr/share/icons/hicolor/32x32/apps/iqleb-app.png",
    "usr/share/icons/hicolor/128x128/apps/iqleb-app.png",
    "usr/share/icons/hicolor/256x256@2/apps/iqleb-app.png",
];

fn deb_payload() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    for path in DEB_PATHS {
        write(&dir.path().join(path), path);
    }
    dir
}

#[test]
fn a_complete_deb_payload_passes() {
    let dir = deb_payload();
    let output = check("deb", dir.path());
    assert!(output.status.success(), "{}", stderr(&output));
}

#[test]
fn the_deb_layout_fails_naming_each_missing_declared_path() {
    for path in DEB_PATHS {
        let dir = deb_payload();
        std::fs::remove_file(dir.path().join(path)).unwrap();
        let output = check("deb", dir.path());
        assert!(!output.status.success(), "passed without {path}");
        let named = if path.ends_with(".desktop") {
            "usr/share/applications/*.desktop"
        } else {
            path
        };
        assert!(
            stderr(&output).contains(named),
            "{path}: {}",
            stderr(&output)
        );
    }
}

#[test]
fn the_deb_layout_needs_exactly_one_desktop_entry() {
    let dir = deb_payload();
    write(
        &dir.path().join("usr/share/applications/Other.desktop"),
        "x",
    );
    let output = check("deb", dir.path());
    assert!(!output.status.success());
    assert!(stderr(&output).contains("usr/share/applications/*.desktop"));
}

#[test]
fn the_deb_layout_does_not_count_an_empty_desktop_entry() {
    let dir = deb_payload();
    write(&dir.path().join("usr/share/applications/Iqleb.desktop"), "");
    assert!(!check("deb", dir.path()).status.success());
}

#[test]
fn an_unknown_layout_is_rejected() {
    let dir = tempfile::tempdir().unwrap();
    let output = check("rpm", dir.path());
    assert!(!output.status.success());
    assert!(stderr(&output).contains("unknown layout 'rpm'"));
}

#[test]
fn stage_install_dir_output_passes_the_windows_zip_check() {
    let tmp = tempfile::tempdir().unwrap();
    for name in ["app.exe", "ext.dll", "pkg.msix"] {
        write(&tmp.path().join(name), name);
    }
    let out = tmp.path().join("install");
    let status = Command::new(env!("CARGO_BIN_EXE_xtask"))
        .arg("stage-install-dir")
        .arg("--exe")
        .arg(tmp.path().join("app.exe"))
        .arg("--dll")
        .arg(tmp.path().join("ext.dll"))
        .arg("--msix")
        .arg(tmp.path().join("pkg.msix"))
        .arg("--out-dir")
        .arg(&out)
        .env("CARGO_MANIFEST_DIR", env!("CARGO_MANIFEST_DIR"))
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert!(status.status.success(), "{}", stderr(&status));
    assert!(check("windows-zip", &out).status.success());
    std::fs::remove_file(out.join("THIRD-PARTY-NOTICES.md")).unwrap();
    assert!(!check("windows-zip", &out).status.success());
}

const WINDOWS_INSTALLER_PATHS: [&str; 10] = [
    "iqleb-app.exe",
    "iqleb.exe",
    "iqleb_shell_ext.dll",
    "iqleb-sparse.msix",
    "Assets/StoreLogo.png",
    "Assets/Square150x150Logo.png",
    "Assets/Square44x44Logo.png",
    "LICENSE",
    "THIRD-PARTY-NOTICES.md",
    "uninstall.exe",
];

fn installed_dir() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    for path in WINDOWS_INSTALLER_PATHS {
        write(&dir.path().join(path), path);
    }
    dir
}

#[test]
fn a_complete_install_directory_passes() {
    let dir = installed_dir();
    let output = check("windows-installer", dir.path());
    assert!(output.status.success(), "{}", stderr(&output));
}

#[test]
fn the_windows_installer_layout_fails_naming_each_missing_declared_file() {
    for path in WINDOWS_INSTALLER_PATHS {
        let dir = installed_dir();
        std::fs::remove_file(dir.path().join(path)).unwrap();
        let output = check("windows-installer", dir.path());
        assert!(!output.status.success(), "passed without {path}");
        assert!(
            stderr(&output).contains(path),
            "{path}: {}",
            stderr(&output)
        );
    }
}

#[test]
fn an_empty_installed_file_counts_as_missing() {
    let dir = installed_dir();
    write(&dir.path().join("iqleb.exe"), "");
    let output = check("windows-installer", dir.path());
    assert!(!output.status.success());
    assert!(stderr(&output).contains("iqleb.exe"));
}

const WINDOWS_STORE_PATHS: [&str; 23] = [
    "AppxManifest.xml",
    "iqleb-app.exe",
    "iqleb.exe",
    "iqleb_shell_ext.dll",
    "LICENSE",
    "THIRD-PARTY-NOTICES.md",
    "Assets/StoreLogo.scale-100.png",
    "Assets/StoreLogo.scale-200.png",
    "Assets/Square44x44Logo.scale-100.png",
    "Assets/Square44x44Logo.scale-200.png",
    "Assets/Square44x44Logo.targetsize-16_altform-unplated.png",
    "Assets/Square44x44Logo.targetsize-24_altform-unplated.png",
    "Assets/Square44x44Logo.targetsize-32_altform-unplated.png",
    "Assets/Square44x44Logo.targetsize-48_altform-unplated.png",
    "Assets/Square44x44Logo.targetsize-256_altform-unplated.png",
    "Assets/Square71x71Logo.scale-100.png",
    "Assets/Square71x71Logo.scale-200.png",
    "Assets/Square150x150Logo.scale-100.png",
    "Assets/Square150x150Logo.scale-200.png",
    "Assets/Square310x310Logo.scale-100.png",
    "Assets/Square310x310Logo.scale-200.png",
    "Assets/Wide310x150Logo.scale-100.png",
    "Assets/Wide310x150Logo.scale-200.png",
];

fn store_dir() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    for path in WINDOWS_STORE_PATHS {
        write(&dir.path().join(path), path);
    }
    dir
}

#[test]
fn a_complete_store_staging_directory_passes() {
    let dir = store_dir();
    let output = check("windows-store", dir.path());
    assert!(output.status.success(), "{}", stderr(&output));
}

#[test]
fn the_windows_store_layout_fails_naming_each_missing_declared_file() {
    for path in WINDOWS_STORE_PATHS {
        let dir = store_dir();
        std::fs::remove_file(dir.path().join(path)).unwrap();
        let output = check("windows-store", dir.path());
        assert!(!output.status.success(), "passed without {path}");
        assert!(
            stderr(&output).contains(path),
            "{path}: {}",
            stderr(&output)
        );
    }
}

#[test]
fn an_empty_store_file_counts_as_missing() {
    let dir = store_dir();
    write(&dir.path().join("Assets/StoreLogo.scale-100.png"), "");
    let output = check("windows-store", dir.path());
    assert!(!output.status.success());
    assert!(stderr(&output).contains("Assets/StoreLogo.scale-100.png"));
}
