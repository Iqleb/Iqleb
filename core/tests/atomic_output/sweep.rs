use super::support::*;
use crate::common::write_file;
use iqleb_core::remove_if_abandoned;

#[test]
fn a_sweep_keeps_a_staging_file_its_own_process_released_but_has_not_renamed_yet() {
    let dir = tempfile::tempdir().unwrap();
    let output = dir.path().join("data.csv");
    let staged = iqleb_core::teardown::TempOutput::reserve(&output).unwrap();
    std::fs::write(staged.path(), "a\n1\n").unwrap();
    staged.unhold();
    age(staged.path());
    let swept = std::fs::canonicalize(dir.path())
        .unwrap()
        .join(staged.path().file_name().unwrap());
    remove_if_abandoned(&swept);
    staged.commit(&output).unwrap();
    assert_eq!(entries(dir.path()), ["data.csv".to_string()]);
}

#[test]
fn a_staging_reservation_does_not_take_the_folder_gate() {
    let dir = tempfile::tempdir().unwrap();
    let staged = iqleb_core::teardown::TempOutput::reserve(&dir.path().join("data.csv")).unwrap();
    assert!(iqleb_core::SweepGate::enter(dir.path()).is_some());
    staged.unhold();
    assert!(iqleb_core::SweepGate::enter(dir.path()).is_some());
    let pending = iqleb_core::lock_pending(dir.path()).unwrap().unwrap();
    assert!(iqleb_core::SweepGate::enter(dir.path()).is_none());
    drop(pending);
}

#[test]
fn a_sweep_keeps_a_staging_file_another_process_wrote_moments_ago() {
    let dir = tempfile::tempdir().unwrap();
    let fresh = write_file(dir.path(), ".1f-0-2b.iqleb-tmp", "a\n1\n");
    remove_if_abandoned(&fresh);
    assert!(fresh.is_file());
}

#[test]
fn a_sweep_removes_an_old_staging_file_no_process_holds() {
    let dir = tempfile::tempdir().unwrap();
    let abandoned = write_file(dir.path(), ".1f-0-2c.iqleb-tmp", "a\n1\n");
    age(&abandoned);
    remove_if_abandoned(&abandoned);
    assert_eq!(entries(dir.path()), Vec::<String>::new());
}

#[test]
fn a_sweep_keeps_an_old_marker_a_live_reservation_of_its_own_process_owns() {
    let dir = tempfile::tempdir().unwrap();
    let marker =
        iqleb_core::ClaimedFile::reserve(&dir.path().join(".0123456789abcdef.iqleb-reserve"))
            .unwrap();
    marker.unhold();
    age(marker.path());
    remove_if_abandoned(marker.path());
    assert!(marker.path().is_file());
}

#[test]
fn a_sweep_keeps_a_staging_file_stamped_two_seconds_ahead_of_the_clock() {
    let dir = tempfile::tempdir().unwrap();
    let ahead = write_file(dir.path(), ".1f-0-2d.iqleb-tmp", "a\n1\n");
    set_modified(&ahead, future(2));
    remove_if_abandoned(&ahead);
    assert!(ahead.is_file());
}

#[test]
fn a_sweep_removes_a_staging_file_stamped_an_hour_ahead_of_the_clock() {
    let dir = tempfile::tempdir().unwrap();
    let ahead = write_file(dir.path(), ".1f-0-2e.iqleb-tmp", "a\n1\n");
    set_modified(&ahead, future(3600));
    remove_if_abandoned(&ahead);
    assert_eq!(entries(dir.path()), Vec::<String>::new());
}

#[cfg(windows)]
#[test]
fn a_commit_stamps_the_staging_file_as_it_releases_its_handle() {
    for on_existing in [
        iqleb_core::OnExisting::Replace,
        iqleb_core::OnExisting::Preserve,
    ] {
        let dir = tempfile::tempdir().unwrap();
        let output = dir.path().join("data.csv");
        let staged = iqleb_core::teardown::TempOutput::reserve(&output).unwrap();
        std::fs::write(staged.path(), "a\n1\n").unwrap();
        age(staged.path());
        let modified =
            |path: &std::path::Path| std::fs::metadata(path).unwrap().modified().unwrap();
        let aged = modified(staged.path());
        staged.commit_with(&output, on_existing).unwrap();
        let stamped = modified(&output).duration_since(aged).unwrap();
        assert!(stamped > std::time::Duration::from_secs(30));
    }
}

#[test]
fn a_sweep_removes_an_old_staging_file_beside_a_live_reservation_of_another_name() {
    let dir = tempfile::tempdir().unwrap();
    let marker =
        iqleb_core::ClaimedFile::reserve(&dir.path().join(".fedcba9876543210.iqleb-reserve"))
            .unwrap();
    let abandoned = write_file(dir.path(), ".1f-0-2f.iqleb-tmp", "a\n1\n");
    age(&abandoned);
    remove_if_abandoned(&abandoned);
    assert!(!abandoned.exists());
    assert!(marker.path().is_file());
}

#[test]
fn a_pending_lock_is_held_on_a_readable_file() {
    let dir = tempfile::tempdir().unwrap();
    let mut pending = iqleb_core::lock_pending(dir.path()).unwrap().unwrap();
    std::io::Read::read(&mut pending, &mut [0]).unwrap();
}
