use std::path::Path;
use std::time::Duration;

const ETXTBSY: i32 = 26;

pub fn write_executable(path: &Path, body: &str) {
    use std::os::unix::fs::PermissionsExt;
    std::fs::write(path, body).unwrap();
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
    wait_until_executable(path);
}

pub fn wait_until_executable(path: &Path) {
    for attempt in 0..2000 {
        match std::process::Command::new(path)
            .arg("--ready")
            .stdout(std::process::Stdio::null())
            .status()
        {
            Ok(_) => return,
            Err(error) => {
                assert_eq!(error.raw_os_error(), Some(ETXTBSY), "{error}");
                assert!(attempt < 1999, "{error}");
                std::thread::sleep(Duration::from_millis(5));
            }
        }
    }
}
