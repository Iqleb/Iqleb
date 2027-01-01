use super::registry::live;
use super::ClaimedFile;

#[test]
fn an_unheld_claim_stays_registered_until_it_is_dropped_and_is_removed_then() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(".staged.iqleb-tmp");
    let claim = ClaimedFile::reserve(&path).unwrap();
    claim.unhold();
    assert!(live().paths.contains(&path));
    assert!(path.exists());
    drop(claim);
    assert!(!path.exists());
    assert!(!live().paths.contains(&path));
}
