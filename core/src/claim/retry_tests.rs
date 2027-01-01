use super::{allow_recreate, open_recreating};
use std::io::ErrorKind;

#[test]
fn a_vanishing_requested_folder_is_retried_exactly_twice_then_the_first_error_is_reported() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path().join("out");
    allow_recreate(&dir);
    let mut opens = 0;
    let error = open_recreating(&dir.join(".f.iqleb-tmp"), || {
        opens += 1;
        std::fs::remove_dir(&dir).ok();
        Err::<(), _>(std::io::Error::new(ErrorKind::NotFound, opens.to_string()))
    })
    .unwrap_err();
    assert_eq!(opens, 3);
    assert_eq!(error.to_string(), "1");
}

#[test]
fn a_folder_nobody_asked_to_create_is_opened_once() {
    let root = tempfile::tempdir().unwrap();
    let mut opens = 0;
    let error = open_recreating(&root.path().join("x").join(".g.iqleb-tmp"), || {
        opens += 1;
        Err::<(), _>(ErrorKind::NotFound.into())
    })
    .unwrap_err();
    assert_eq!(opens, 1);
    assert_eq!(error.kind(), ErrorKind::NotFound);
}
