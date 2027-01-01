use super::*;

#[test]
fn an_unreadable_committed_output_is_a_write_failure() {
    let dir = tempfile::tempdir().unwrap();
    let error = output_len(&dir.path().join("gone.parquet")).unwrap_err();

    assert_eq!(error.kind(), "write-failed", "{error}");
    assert!(!error.to_string().contains("Could not read"), "{error}");
}
