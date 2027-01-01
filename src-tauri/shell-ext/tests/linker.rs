#![cfg(all(windows, target_env = "msvc"))]

use std::os::windows::ffi::OsStrExt;
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};
use windows::core::{s, PCWSTR};
use windows::Win32::Foundation::FreeLibrary;
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};

#[test]
fn cdylib_links_without_lnk4104_and_exports_com_entry_points() {
    let unique = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let target = std::env::temp_dir().join(format!(
        "iqleb-shell-ext-linker-{}-{unique}",
        std::process::id()
    ));
    let output = Command::new(std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into()))
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .args([
            "build",
            "--locked",
            "-p",
            "iqleb-shell-ext",
            "--lib",
            "--target-dir",
        ])
        .arg(&target)
        .output()
        .unwrap();
    let log = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let dll = target.join("debug/iqleb_shell_ext.dll");
    let exports = if output.status.success() {
        let wide: Vec<u16> = dll.as_os_str().encode_wide().chain(Some(0)).collect();
        unsafe {
            let module = LoadLibraryW(PCWSTR(wide.as_ptr())).unwrap();
            let found = [s!("DllGetClassObject"), s!("DllCanUnloadNow")]
                .map(|name| GetProcAddress(module, name).is_some());
            FreeLibrary(module).unwrap();
            found
        }
    } else {
        [false; 2]
    };
    std::fs::remove_dir_all(&target).unwrap();
    assert!(output.status.success(), "{log}");
    assert!(!log.contains("LNK4104"), "{log}");
    assert!(!log.contains("warning: linker stdout"), "{log}");
    assert_eq!(exports, [true; 2]);
}
