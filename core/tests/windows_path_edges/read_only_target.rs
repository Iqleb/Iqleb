use super::support::*;
use iqleb_core::OnExisting;
use std::path::{Path, PathBuf};

struct WriteDenied(PathBuf);

impl Drop for WriteDenied {
    fn drop(&mut self) {
        allow_writes(&self.0);
    }
}

#[cfg(windows)]
fn icacls(dir: &Path, args: &[&str]) -> bool {
    std::process::Command::new("icacls")
        .arg(dir)
        .args(args)
        .stdin(std::process::Stdio::null())
        .output()
        .is_ok_and(|output| output.status.success())
}

#[cfg(windows)]
fn forbid_writes(dir: &Path) {
    let user = std::env::var("USERNAME").unwrap();
    assert!(icacls(dir, &["/deny", &format!("{user}:(WD,AD)")]));
}

#[cfg(windows)]
fn allow_writes(dir: &Path) {
    let user = std::env::var("USERNAME").unwrap();
    icacls(dir, &["/remove:d", &user]);
}

#[cfg(unix)]
fn forbid_writes(dir: &Path) {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o555)).unwrap();
}

#[cfg(unix)]
fn allow_writes(dir: &Path) {
    use std::os::unix::fs::PermissionsExt;
    let _ = std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o755));
}

#[cfg(not(any(unix, windows)))]
fn forbid_writes(_dir: &Path) {}

#[cfg(not(any(unix, windows)))]
fn allow_writes(_dir: &Path) {}

fn deny_writes(dir: &Path) -> Option<WriteDenied> {
    forbid_writes(dir);
    let denied = WriteDenied(dir.to_path_buf());
    let probe = dir.join("probe");
    if std::fs::File::create(&probe).is_ok() {
        let _ = std::fs::remove_file(&probe);
        return None;
    }
    Some(denied)
}

#[test]
fn refuses_an_unwritable_target_folder_and_leaves_it_empty() {
    let tmp = tempfile::tempdir().unwrap();
    let input = csv_in(tmp.path());
    let target = tmp.path().join("locked");
    std::fs::create_dir(&target).unwrap();
    let Some(_denied) = deny_writes(&target) else {
        return eprintln!("SKIPPED: folder permissions do not apply to this user");
    };

    let error = to_jsonl(&input, &target.join("data.jsonl"), OnExisting::Replace).unwrap_err();

    assert_eq!(error.kind(), "write-failed", "{error}");
    assert!(error.to_string().contains("locked"), "{error}");
    assert!(entries(&target).is_empty());
    assert_eq!(std::fs::read_to_string(&input).unwrap(), CSV);
}

#[cfg(windows)]
#[test]
fn converts_into_a_folder_with_the_read_only_attribute() {
    let tmp = tempfile::tempdir().unwrap();
    let input = csv_in(tmp.path());
    let target = tmp.path().join("flagged");
    std::fs::create_dir(&target).unwrap();
    let mut permissions = std::fs::metadata(&target).unwrap().permissions();
    permissions.set_readonly(true);
    std::fs::set_permissions(&target, permissions.clone()).unwrap();

    let result = to_jsonl(&input, &target.join("data.jsonl"), OnExisting::Replace);
    let names = entries(&target);
    #[allow(clippy::permissions_set_readonly_false)]
    permissions.set_readonly(false);
    std::fs::set_permissions(&target, permissions).unwrap();

    result.unwrap();
    assert_eq!(names, ["data.jsonl"]);
}
