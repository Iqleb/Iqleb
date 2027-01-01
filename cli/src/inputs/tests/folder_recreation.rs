use super::*;

#[test]
fn a_folder_the_run_was_asked_to_create_is_created_again_when_it_vanishes_before_staging() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path().join("out");
    create_output_dir(&dir).unwrap();
    std::fs::remove_dir(&dir).unwrap();
    let claim = iqleb_core::ClaimedFile::reserve(&dir.join(".a.iqleb-tmp")).unwrap();
    assert!(claim.path().exists());
}

#[test]
fn a_folder_that_already_existed_is_created_again_when_another_run_removes_it() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path().join("out");
    std::fs::create_dir(&dir).unwrap();
    create_output_dir(&dir).unwrap();
    std::fs::remove_dir(&dir).unwrap();
    let claim = iqleb_core::ClaimedFile::create(&dir.join(".b.iqleb-tmp")).unwrap();
    assert!(claim.path().exists());
}

#[test]
fn a_mirrored_folder_is_created_again_when_it_vanishes_before_staging() {
    let root = tempfile::tempdir().unwrap();
    let out = root.path().join("out");
    create_output_dir(&out).unwrap();
    let output = out.join("sub").join("deep").join("a.csv");
    contained_output_dir(&output, &out).unwrap();
    std::fs::remove_dir(output.parent().unwrap()).unwrap();
    std::fs::remove_dir(out.join("sub")).unwrap();
    let claim = iqleb_core::ClaimedFile::reserve(&output.with_file_name(".c.iqleb-tmp")).unwrap();
    assert!(claim.path().exists());
}

#[test]
fn a_vanishing_folder_is_retried_exactly_twice_then_the_first_error_is_reported() {
    let mut attempts = 0;
    let mut repairs = 0;
    let error = retry_not_found(
        || {
            attempts += 1;
            Err::<(), _>(std::io::Error::new(
                std::io::ErrorKind::NotFound,
                attempts.to_string(),
            ))
        },
        || repairs += 1,
    )
    .unwrap_err();
    assert_eq!((attempts, repairs), (3, 2));
    assert_eq!(error.to_string(), "1");
}

#[test]
fn an_error_other_than_not_found_is_never_retried() {
    let mut attempts = 0;
    let error = retry_not_found(
        || {
            attempts += 1;
            Err::<(), _>(std::io::ErrorKind::PermissionDenied.into())
        },
        || {},
    )
    .unwrap_err();
    assert_eq!(attempts, 1);
    assert_eq!(error.kind(), std::io::ErrorKind::PermissionDenied);
}

#[test]
fn a_folder_removed_between_the_existence_check_and_creation_is_created_again() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path().join("out").join("deep");
    let mut attempts = 0;
    retry_not_found(
        || {
            attempts += 1;
            if attempts == 1 {
                return Err(std::io::ErrorKind::NotFound.into());
            }
            create_tracked(&dir)
        },
        || {},
    )
    .unwrap();
    assert_eq!(attempts, 2);
    assert!(dir.is_dir());
}

#[test]
fn an_output_root_removed_before_canonicalising_is_created_again() {
    let root = tempfile::tempdir().unwrap();
    let out = root.path().join("out");
    create_output_dir(&out).unwrap();
    std::fs::remove_dir(&out).unwrap();
    assert_eq!(
        canonical_requested(&out, &out).unwrap(),
        std::fs::canonicalize(&out).unwrap()
    );
    assert!(out.is_dir());
}

#[test]
fn a_folder_nobody_requested_is_not_created_by_canonicalising_it() {
    let root = tempfile::tempdir().unwrap();
    let missing = root.path().join("missing");
    assert!(canonical_requested(&missing, &missing).is_err());
    assert!(!missing.exists());
}

#[test]
fn a_mirrored_ancestor_removed_before_canonicalising_is_created_again() {
    let root = tempfile::tempdir().unwrap();
    let out = root.path().join("out");
    create_output_dir(&out).unwrap();
    let sub = out.join("sub");
    assert!(canonical_requested(&sub, &out).is_ok());
    assert!(sub.is_dir());
    let elsewhere = root.path().join("elsewhere");
    assert!(canonical_requested(&elsewhere, &out).is_err());
}

#[test]
fn an_output_root_removed_before_the_ancestor_scan_is_created_again() {
    let root = tempfile::tempdir().unwrap();
    let out = root.path().join("out");
    create_output_dir(&out).unwrap();
    std::fs::remove_dir(&out).unwrap();
    let parent = out.join("sub").join("deep");
    assert_eq!(existing_ancestor(&parent, &out), out);
    assert!(out.is_dir());
}

#[test]
fn an_unrequested_output_root_is_not_created_by_the_ancestor_scan() {
    let root = tempfile::tempdir().unwrap();
    let out = root.path().join("out");
    let parent = out.join("sub");
    assert_eq!(existing_ancestor(&parent, &out), root.path());
    assert!(!out.exists());
}

#[test]
fn contained_output_dir_recreates_a_requested_root_that_vanished() {
    let root = tempfile::tempdir().unwrap();
    let out = root.path().join("out");
    create_output_dir(&out).unwrap();
    std::fs::remove_dir(&out).unwrap();
    contained_output_dir(&out.join("sub").join("a.csv"), &out).unwrap();
    assert!(out.join("sub").is_dir());
}

#[test]
fn contained_output_dir_recreates_a_mirrored_folder_that_vanished() {
    let root = tempfile::tempdir().unwrap();
    let out = root.path().join("out");
    create_output_dir(&out).unwrap();
    let output = out.join("sub").join("a.csv");
    contained_output_dir(&output, &out).unwrap();
    std::fs::remove_dir(out.join("sub")).unwrap();
    contained_output_dir(&output, &out).unwrap();
    assert!(out.join("sub").is_dir());
}

#[test]
fn contained_output_dir_keeps_the_original_error_for_an_unrequested_missing_root() {
    let root = tempfile::tempdir().unwrap();
    let missing = root.path().join("missing");
    let error = contained_output_dir(&missing.join("sub").join("a.csv"), &missing).unwrap_err();
    assert!(
        error.starts_with(&format!("{}: ", missing.display())),
        "{error}"
    );
    let not_found = std::fs::metadata(&missing).unwrap_err().to_string();
    assert!(error.ends_with(&not_found), "{error}");
    assert!(!missing.exists());
}
