use std::path::{Path, PathBuf};

use super::check;

const FAT_SECTORS_AT: usize = 44;
const MINI_FAT_SECTORS_AT: usize = 64;
const SHIFT: u32 = 9;
const SECTORS: u64 = 75;

fn patched(dir: &Path, fat: u32, mini: u32) -> PathBuf {
    let source =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/xls/dense_block.xls");
    let mut bytes = std::fs::read(source).unwrap();
    bytes[FAT_SECTORS_AT..FAT_SECTORS_AT + 4].copy_from_slice(&fat.to_le_bytes());
    bytes[MINI_FAT_SECTORS_AT..MINI_FAT_SECTORS_AT + 4].copy_from_slice(&mini.to_le_bytes());
    let path = dir.join("book.xls");
    std::fs::write(&path, bytes).unwrap();
    path
}

fn reserve_refused(path: &Path, budget: u64) -> bool {
    check(path, budget)
        .err()
        .is_some_and(|error| error.to_string().contains("makes the reader reserve"))
}

#[test]
fn the_mini_fat_count_is_read_from_its_own_header_word() {
    let dir = tempfile::tempdir().unwrap();
    let path = patched(dir.path(), 0, 2);
    let reserved = 2u64 << SHIFT;
    assert!(!reserve_refused(&path, reserved));
    assert!(reserve_refused(&path, reserved - 1));
}

#[test]
fn a_fat_sector_is_reserved_at_the_sector_size() {
    let dir = tempfile::tempdir().unwrap();
    let path = patched(dir.path(), SECTORS as u32, 0);
    let reserved = SECTORS << SHIFT;
    assert!(!reserve_refused(&path, reserved));
    assert!(reserve_refused(&path, reserved - 1));
}

#[test]
fn fat_and_mini_fat_sectors_are_reserved_together() {
    let dir = tempfile::tempdir().unwrap();
    let path = patched(dir.path(), 10, 3);
    let reserved = 13u64 << SHIFT;
    assert!(!reserve_refused(&path, reserved));
    assert!(reserve_refused(&path, reserved - 1));
}
