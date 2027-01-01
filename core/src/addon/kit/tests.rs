#[cfg(unix)]
#[test]
fn the_working_folder_is_for_its_owner_only() {
    use std::os::unix::fs::PermissionsExt;
    let folder = super::work_folder().unwrap();
    let mode = folder.path().metadata().unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o700);
}
