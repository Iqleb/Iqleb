use super::{open_for_write, staged_temp};
use std::io::Write;
use std::os::unix::fs::PermissionsExt;

#[test]
fn a_staged_temporary_copy_is_owner_only_from_creation_through_writing() {
    let temp = staged_temp().unwrap();
    let mut file = open_for_write(&temp).unwrap();
    file.write_all(b"data").unwrap();
    let mode = std::fs::metadata(temp.path()).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o600);
}
