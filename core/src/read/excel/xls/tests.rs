mod read_errors;

use super::*;
use std::sync::mpsc;
use std::time::Duration;

#[test]
fn a_looping_difat_chain_is_refused_without_hanging() {
    let mut bytes = vec![0xFF; 1024];
    bytes[..8].copy_from_slice(&[0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1]);
    for at in [44, 64, 72] {
        bytes[at..at + 4].copy_from_slice(&0u32.to_le_bytes());
    }
    bytes[30..32].copy_from_slice(&9u16.to_le_bytes());
    bytes[68..72].copy_from_slice(&0u32.to_le_bytes());
    bytes[1020..1024].copy_from_slice(&0u32.to_le_bytes());
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("loop.xls");
    std::fs::write(&path, bytes).unwrap();
    let (sender, receiver) = mpsc::channel();
    std::thread::spawn(move || {
        sender.send(normalized(&path, &Budget::new(&path, u64::MAX)).is_err())
    });
    assert_eq!(receiver.recv_timeout(Duration::from_secs(5)), Ok(true));
}

#[test]
fn a_workbook_that_cannot_be_opened_is_refused_instead_of_passed_on_unchecked() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("gone.xls");
    let budget = Budget::new(&path, u64::MAX);
    let guarded = guard::check(&path, u64::MAX).unwrap_err();
    let repaired = normalized(&path, &budget).err().unwrap();
    for error in [guarded, repaired] {
        assert_eq!(error.kind(), "read-failed", "{error}");
        assert!(error.to_string().contains("gone.xls"), "{error}");
    }
}
