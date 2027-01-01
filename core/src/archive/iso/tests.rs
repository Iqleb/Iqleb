use super::{susp, IsoReader, WORK};
use crate::archive::{EntryReader, ReadError};
use crate::document_security::expansion_ceiling;

const SECTOR: usize = 2048;
const SMALL: usize = 64;
const SCALE: usize = 8;
const ROOT: usize = 18;
const PER_SECTOR: usize = 30;

fn both(value: usize) -> [u8; 8] {
    let value = value as u32;
    let mut bytes = [0; 8];
    bytes[..4].copy_from_slice(&value.to_le_bytes());
    bytes[4..].copy_from_slice(&value.to_be_bytes());
    bytes
}

fn record(name: &[u8], lba: usize, size: usize, fields: &[u8]) -> Vec<u8> {
    let mut out = vec![0; 2];
    out.extend([both(lba), both(size)].concat());
    out.extend([120, 9, 13, 12, 26, 40, 0, 2, 0, 0, 1, 0, 0, 1]);
    out.push(name.len() as u8);
    out.extend(name);
    out.extend(fields);
    out[0] = out.len() as u8;
    out
}

fn seeded_folders(count: usize) -> Vec<u8> {
    let sectors = count.div_ceil(PER_SECTOR) + 1;
    let first = ROOT + sectors;
    let root = record(&[0], ROOT, sectors * SECTOR, b"SP\x07\x01\xbe\xef\0");
    let mut out = vec![0; (first + count) * SECTOR];
    out[16 * SECTOR..][..6].copy_from_slice(b"\x01CD001");
    out[16 * SECTOR + 128..][..2].copy_from_slice(&[0, 8]);
    out[16 * SECTOR + 156..][..34].copy_from_slice(&root[..34]);
    out[17 * SECTOR..][..6].copy_from_slice(b"\xffCD001");
    out[ROOT * SECTOR..][..root.len()].copy_from_slice(&root);
    for index in 0..count {
        let name = format!("D{index:04}");
        let size = (count - index) * SECTOR;
        let bytes = record(name.as_bytes(), first + index, size, b"");
        let sector = ROOT + 1 + index / PER_SECTOR;
        let at = sector * SECTOR + index % PER_SECTOR * bytes.len();
        out[at..][..bytes.len()].copy_from_slice(&bytes);
    }
    out
}

fn read(bytes: &[u8]) -> (u64, Result<(), ReadError>) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("in.iso");
    std::fs::write(&path, bytes).unwrap();
    WORK.set(0);
    let outcome = IsoReader::open(&path).map(|_| ());
    (WORK.get(), outcome)
}

#[test]
fn folder_work_is_bounded_by_the_image() {
    let (small, _) = read(&seeded_folders(SMALL));
    let (large, outcome) = read(&seeded_folders(SCALE * SMALL));
    let bound = SCALE as u64 * small + 64;
    assert!(small > 0 && large <= bound, "{small} then {large}");
    assert!(matches!(outcome, Err(ReadError::Damaged(_))), "{outcome:?}");
}

#[test]
fn every_continuation_area_counts_against_the_reading_limit() {
    let area = [both(0), both(0), both(SMALL)].concat();
    let fields = [b"CE\x1c\x01", &area[..]].concat();
    let mut file = tempfile::tempfile().unwrap();
    file.set_len(SECTOR as u64).unwrap();
    let ceiling = expansion_ceiling(SECTOR as u64, u64::MAX);
    let mut read = |mut before: u64| susp::parse(&fields, &mut file, SECTOR as u64, &mut before);

    assert!(read(ceiling - SMALL as u64).is_ok());
    assert!(matches!(
        read(ceiling - SMALL as u64 + 1),
        Err(ReadError::Damaged(_))
    ));
}

fn files(count: usize, size: usize) -> tempfile::NamedTempFile {
    let mut bytes = seeded_folders(count);
    for index in 0..count {
        let mut entry = record(format!("F{index:04}").as_bytes(), 0, size, b"");
        entry[25] = 0;
        let sector = ROOT + 1 + index / PER_SECTOR;
        let at = sector * SECTOR + index % PER_SECTOR * entry.len();
        bytes[at..][..entry.len()].copy_from_slice(&entry);
    }
    let file = tempfile::NamedTempFile::new().unwrap();
    std::fs::write(file.path(), bytes).unwrap();
    file
}

fn admitted(count: usize) -> u64 {
    let file = files(count, SMALL);
    let mut reader = IsoReader::open(file.path()).unwrap();
    while reader.next_entry().unwrap().is_some() {}
    reader.admitted
}

#[test]
fn file_bodies_are_counted_against_the_image() {
    assert_eq!(admitted(SMALL), (SMALL * SMALL) as u64);
    assert_eq!(admitted(SCALE * SMALL), (SCALE * SMALL * SMALL) as u64);

    let size = ROOT * SECTOR;
    let file = files(SMALL, size);
    let mut reader = IsoReader::open(file.path()).unwrap();
    let len = file.as_file().metadata().unwrap().len();
    reader.admitted = expansion_ceiling(len, u64::MAX) - size as u64;
    assert!(reader.next_entry().unwrap().is_some());
    assert!(matches!(reader.next_entry(), Err(ReadError::Damaged(_))));
}
