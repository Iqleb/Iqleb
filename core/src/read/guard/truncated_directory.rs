use super::*;
use crate::IqlebError;
use std::path::Path;

fn central_record(uncompressed: u32, name_len: u16, name: &[u8]) -> Vec<u8> {
    let mut record = Vec::new();
    record.extend_from_slice(&CENTRAL_HEADER_SIG.to_le_bytes());
    record.extend_from_slice(&[20, 0, 20, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
    record.extend_from_slice(&[0; 8]);
    record.extend_from_slice(&uncompressed.to_le_bytes());
    record.extend_from_slice(&name_len.to_le_bytes());
    record.extend_from_slice(&[0; 16]);
    record.extend_from_slice(name);
    record
}

fn directory_cut_in_its_last_record(dir: &Path, cut_record_size: u32) -> std::path::PathBuf {
    let mut bytes = central_record(600, 1, b"a");
    bytes.extend(central_record(cut_record_size, u16::MAX, b"cut"));
    let size = bytes.len() as u32;
    bytes.extend_from_slice(&EOCD_SIG.to_le_bytes());
    bytes.extend_from_slice(&[0; 4]);
    bytes.extend_from_slice(&2u16.to_le_bytes());
    bytes.extend_from_slice(&2u16.to_le_bytes());
    bytes.extend_from_slice(&size.to_le_bytes());
    bytes.extend_from_slice(&[0; 6]);
    let path = dir.join("cut.xlsx");
    std::fs::write(&path, bytes).unwrap();
    path
}

#[test]
fn a_truncated_central_directory_is_checked_with_the_partial_total() {
    let dir = tempfile::tempdir().unwrap();
    let path = directory_cut_in_its_last_record(dir.path(), 600);
    let error = check_zip_expansion(&path, 1000).unwrap_err();
    assert!(
        matches!(error, IqlebError::DecompressionBomb { .. }),
        "{error}"
    );
}

#[test]
fn a_truncated_central_directory_under_the_limit_passes() {
    let dir = tempfile::tempdir().unwrap();
    let path = directory_cut_in_its_last_record(dir.path(), 100);
    assert!(check_zip_expansion(&path, 1000).is_ok());
}
