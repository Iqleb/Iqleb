use super::inflated::{check, check_cached, Cache};
use super::support::*;
use super::*;
use std::sync::Mutex;
use std::time::{Duration, SystemTime};

const SHEET_PART: &str = "xl/worksheets/sheet1.xml";

fn stamp(path: &Path, seconds: u64) {
    let file = std::fs::OpenOptions::new().write(true).open(path).unwrap();
    file.set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(seconds))
        .unwrap();
}

fn declare_sheet_size(path: &Path, bytes: u32) {
    let mut data = std::fs::read(path).unwrap();
    let mut at = 0;
    while let Some(found) = data[at..]
        .windows(4)
        .position(|w| w == [0x50, 0x4b, 0x01, 0x02])
    {
        let header = at + found;
        let name_len = u16::from_le_bytes([data[header + 28], data[header + 29]]) as usize;
        if &data[header + 46..header + 46 + name_len] == SHEET_PART.as_bytes() {
            data[header + 24..header + 28].copy_from_slice(&bytes.to_le_bytes());
            std::fs::write(path, data).unwrap();
            return;
        }
        at = header + 4;
    }
    panic!("sheet part not found");
}

fn verify(cache: &Cache, path: &Path, ceiling: u64) -> Result<(), IqlebError> {
    check_cached(cache, path, &related_parts_of(path).unwrap(), ceiling)
}

#[test]
fn a_verified_file_is_not_trusted_under_a_lower_ceiling() {
    let dir = tempfile::tempdir().unwrap();
    let path = write_xlsx_with(dir.path(), &inline_body(4), &[]);
    let cache: Cache = Mutex::new(None);
    verify(&cache, &path, u64::MAX).unwrap();
    verify(&cache, &path, u64::MAX).unwrap();
    assert!(verify(&cache, &path, 1).is_err());
}

#[test]
fn a_verified_file_that_changed_length_is_checked_again() {
    let dir = tempfile::tempdir().unwrap();
    let path = write_xlsx_with(dir.path(), &inline_body(4), &[]);
    let ceiling = inline_body(4).len() as u64;
    stamp(&path, 1000);
    let cache: Cache = Mutex::new(None);
    verify(&cache, &path, ceiling).unwrap();
    write_xlsx_with(dir.path(), &inline_body(5), &[]);
    stamp(&path, 1000);
    assert!(verify(&cache, &path, ceiling).is_err());
}

#[test]
fn a_verified_file_that_changed_only_its_modified_time_is_checked_again() {
    let dir = tempfile::tempdir().unwrap();
    let path = write_xlsx_with(dir.path(), &inline_body(4), &[]);
    let ceiling = inline_body(4).len() as u64;
    stamp(&path, 1000);
    let cache: Cache = Mutex::new(None);
    verify(&cache, &path, ceiling).unwrap();
    declare_sheet_size(&path, ceiling as u32 + 1);
    stamp(&path, 2000);
    assert!(verify(&cache, &path, ceiling).is_err());
}

#[test]
fn an_unchanged_verified_file_is_not_read_again() {
    let dir = tempfile::tempdir().unwrap();
    let path = write_xlsx_with(dir.path(), &inline_body(4), &[]);
    let ceiling = inline_body(4).len() as u64;
    stamp(&path, 1000);
    let cache: Cache = Mutex::new(None);
    verify(&cache, &path, ceiling).unwrap();
    declare_sheet_size(&path, ceiling as u32 + 1);
    stamp(&path, 1000);
    verify(&cache, &path, ceiling).unwrap();
}

#[test]
fn a_verified_file_does_not_vouch_for_another_path_of_the_same_size_and_time() {
    let first_dir = tempfile::tempdir().unwrap();
    let second_dir = tempfile::tempdir().unwrap();
    let first = write_xlsx_with(first_dir.path(), &inline_body(4), &[]);
    let second = write_xlsx_with(second_dir.path(), &inline_body(4), &[]);
    let ceiling = inline_body(4).len() as u64;
    declare_sheet_size(&second, ceiling as u32 + 1);
    stamp(&first, 1000);
    stamp(&second, 1000);
    let cache: Cache = Mutex::new(None);
    verify(&cache, &first, ceiling).unwrap();
    assert!(verify(&cache, &second, ceiling).is_err());
}

#[test]
fn a_file_verified_on_this_thread_is_not_checked_again_after_another_thread_verifies_a_different_file(
) {
    let dir = tempfile::tempdir().unwrap();
    let other_dir = tempfile::tempdir().unwrap();
    let path = write_xlsx_with(dir.path(), &inline_body(4), &[]);
    let other = write_xlsx_with(other_dir.path(), &inline_body(4), &[]);
    let ceiling = inline_body(4).len() as u64;
    stamp(&path, 1000);
    check(&path, &related_parts_of(&path).unwrap(), ceiling).unwrap();
    std::thread::scope(|scope| {
        scope.spawn(|| check(&other, &related_parts_of(&other).unwrap(), ceiling).unwrap());
    });
    declare_sheet_size(&path, ceiling as u32 + 1);
    stamp(&path, 1000);

    check(&path, &related_parts_of(&path).unwrap(), ceiling).unwrap();
}
