use super::tests::books_probed_once;
use super::*;

#[test]
fn adoption_stops_at_the_applied_cap() {
    let dir = tempfile::tempdir().unwrap();
    let _shared = share_archives(&[]);
    SHARED_INPUT_CAP.set(3);
    assert_eq!(books_probed_once(dir.path(), 6), 3);
}
