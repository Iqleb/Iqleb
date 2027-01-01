use iqleb_core::{allow_recreate, ClaimedFile};
use std::io::ErrorKind;

#[test]
fn a_requested_folder_that_vanished_is_created_again_for_a_reservation() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path().join("out");
    allow_recreate(&dir);
    let claim = ClaimedFile::reserve(&dir.join(".a.iqleb-tmp")).unwrap();
    assert!(claim.path().exists());
}

#[test]
fn a_requested_folder_that_vanished_is_created_again_for_a_claim() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path().join("out");
    allow_recreate(&dir);
    let claim = ClaimedFile::create(&dir.join(".b.iqleb-tmp")).unwrap();
    assert!(claim.path().exists());
}

#[test]
fn a_requested_nested_folder_is_created_again_with_its_parents() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path().join("out").join("deep");
    allow_recreate(&dir);
    let claim = ClaimedFile::create(&dir.join(".c.iqleb-tmp")).unwrap();
    assert!(claim.path().exists());
}

#[test]
fn a_folder_nobody_asked_to_create_keeps_being_refused() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path().join("elsewhere");
    let error = ClaimedFile::create(&dir.join(".d.iqleb-tmp")).unwrap_err();
    assert_eq!(error.kind(), ErrorKind::NotFound);
    assert!(!dir.exists());
    let error = ClaimedFile::reserve(&dir.join(".d.iqleb-tmp")).unwrap_err();
    assert_eq!(error.kind(), ErrorKind::NotFound);
    assert!(!dir.exists());
}

#[cfg(unix)]
#[test]
fn a_requested_folder_that_cannot_be_created_reports_the_original_error() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path().join("out");
    std::os::unix::fs::symlink(root.path().join("gone"), &dir).unwrap();
    allow_recreate(&dir);
    let error = ClaimedFile::create(&dir.join(".e.iqleb-tmp")).unwrap_err();
    assert_eq!(error.kind(), ErrorKind::NotFound);
    assert!(!root.path().join("gone").exists());
}
