use super::charge_tests::package;
use super::*;

fn workbook_with_members(dir: &Path) -> std::path::PathBuf {
    package(
        dir,
        &[WORKBOOK, STYLES].map(|entry| (entry, vec![0x99, 0x00])),
    )
}

#[test]
fn a_well_formed_package_is_intact() {
    let dir = tempfile::tempdir().unwrap();
    assert!(package_is_intact(&workbook_with_members(dir.path())));
}

#[test]
fn a_package_that_cannot_be_read_is_not_reported_as_damaged() {
    let dir = tempfile::tempdir().unwrap();
    assert!(package_is_intact(dir.path()));
    assert!(package_is_intact(&dir.path().join("missing.xlsb")));
}

const LONG_LOCAL_NAME: usize = 60_000;
const SMALL_RECORD: usize = 47;

fn names_agree(local_name: &[u8], records: usize) -> bool {
    let mut bytes = b"PK\x03\x04".to_vec();
    bytes.extend([0u8; 22]);
    bytes.extend((local_name.len() as u16).to_le_bytes());
    bytes.extend([0u8; 2]);
    bytes.extend(local_name);
    let start = bytes.len() as u64;
    for _ in 0..records {
        let mut record = [0u8; 46];
        record[..4].copy_from_slice(b"PK\x01\x02");
        record[28..30].copy_from_slice(&1u16.to_le_bytes());
        bytes.extend(record);
        bytes.push(b'a');
    }
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("many.zip");
    std::fs::write(&path, bytes).unwrap();
    consumed_names_agree(&mut File::open(&path).unwrap(), start).unwrap()
}

fn local_name_bytes_read(records: usize) -> u64 {
    LOCAL_NAME_BYTES.with(|bytes| bytes.set(0));
    assert!(names_agree(&vec![b'a'; LONG_LOCAL_NAME], records));
    LOCAL_NAME_BYTES.with(|bytes| bytes.get())
}

#[test]
fn small_central_records_aimed_at_one_long_local_name_cost_a_bounded_read_each() {
    let records = 250;
    let bytes = local_name_bytes_read(records);
    assert!(bytes <= 2 * (records * SMALL_RECORD) as u64, "{bytes}");
}

#[test]
fn the_local_name_bytes_read_grow_linearly_with_the_directory() {
    let small = local_name_bytes_read(250);
    let large = local_name_bytes_read(2000);
    assert!(large <= 8 * small + 1024, "{small} {large}");
}

#[test]
fn a_long_local_name_whose_prefix_looks_consumed_is_not_refused() {
    let long = format!("xl/worksheets/{}.binzzz", "a".repeat(47));
    assert!(names_agree(long.as_bytes(), 1));
}
