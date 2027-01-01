use super::*;

#[test]
fn a_missing_file_is_refused_with_a_reason() {
    let folder = tempfile::tempdir().unwrap();
    let missing = folder.path().join("missing.xlsx");
    assert!(!open_and_wait(&missing).unwrap_err().is_empty());
}
