use std::path::Path;
use std::process::{Command, Output, Stdio};

const SECTION_RVA: u32 = 0x1000;
const SECTION_RAW: usize = 0x200;
const OPTIONAL: usize = 0x98;

fn put32(out: &mut [u8], at: usize, value: u32) {
    out[at..at + 4].copy_from_slice(&value.to_le_bytes());
}

fn image_importing(name: &str) -> Vec<u8> {
    let names = 40;
    let mut body = vec![0u8; names];
    put32(&mut body, 12, SECTION_RVA + names as u32);
    body.extend_from_slice(name.as_bytes());
    body.push(0);

    let mut out = vec![0u8; SECTION_RAW];
    out[..2].copy_from_slice(b"MZ");
    put32(&mut out, 0x3c, 0x80);
    out[0x80..0x84].copy_from_slice(b"PE\0\0");
    out[0x86] = 1;
    out[0x94] = 240;
    out[OPTIONAL..OPTIONAL + 2].copy_from_slice(&0x20bu16.to_le_bytes());
    put32(&mut out, OPTIONAL + 108, 16);
    put32(&mut out, OPTIONAL + 120, SECTION_RVA);
    let section = OPTIONAL + 240;
    put32(&mut out, section + 12, SECTION_RVA);
    put32(&mut out, section + 16, body.len() as u32);
    put32(&mut out, section + 20, SECTION_RAW as u32);
    out.extend_from_slice(&body);
    out
}

fn check(file: &Path) -> Output {
    Command::new(env!("CARGO_BIN_EXE_xtask"))
        .arg("check-pe-imports")
        .arg(file)
        .stdin(Stdio::null())
        .output()
        .unwrap()
}

fn check_import(name: &str) -> Output {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("fixture.exe");
    std::fs::write(&file, image_importing(name)).unwrap();
    check(&file)
}

#[test]
fn every_visual_cpp_runtime_library_is_refused() {
    for name in [
        "VCRUNTIME140.dll",
        "vcruntime140_1.dll",
        "VCRUNTIME140D.dll",
        "MSVCP140.dll",
        "msvcp140_atomic_wait.dll",
        "msvcr120.dll",
        "concrt140.dll",
        "vccorlib140.dll",
        "VCOMP140.DLL",
    ] {
        let output = check_import(name);
        let error = String::from_utf8(output.stderr).unwrap();
        assert!(!output.status.success(), "{name}");
        assert!(error.contains(&format!("imports {name}")), "{error}");
    }
}

#[test]
fn the_c_runtime_that_windows_carries_is_accepted() {
    for name in [
        "msvcrt.dll",
        "ucrtbase.dll",
        "api-ms-win-crt-runtime-l1-1-0.dll",
        "msvcp_win.dll",
        "msvcp60.dll",
        "msvcp110_win.dll",
    ] {
        let output = check_import(name);
        assert!(output.status.success(), "{name}");
    }
}

#[cfg(all(windows, target_env = "msvc"))]
#[test]
fn a_workspace_binary_imports_no_visual_cpp_runtime() {
    let output = check(Path::new(env!("CARGO_BIN_EXE_xtask")));
    let listed = String::from_utf8(output.stdout)
        .unwrap()
        .to_ascii_lowercase();
    assert!(listed.contains("import kernel32.dll"), "{listed}");
    assert!(!listed.contains("vcruntime"), "{listed}");
}
