use super::check;
use crate::read::excel::xls::ENTRY_STEPS;

const SECTOR: usize = 512;
const ENTRY: usize = 128;
const FREE: u32 = 0xFFFF_FFFF;
const END: u32 = 0xFFFF_FFFE;
const FAT_MARK: u32 = 0xFFFF_FFFD;
const WORKBOOK_SECTORS: usize = 8;
const BASE_ENTRIES: usize = 64;

fn set_u32(bytes: &mut [u8], at: usize, value: u32) {
    bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
}

fn set_entry(directory: &mut [u8], slot: usize, name: &str, kind: u8, start: u32, size: u32) {
    let base = slot * ENTRY;
    for (index, unit) in name.encode_utf16().enumerate() {
        directory[base + index * 2..base + index * 2 + 2].copy_from_slice(&unit.to_le_bytes());
    }
    let name_bytes = (name.len() as u16 + 1) * 2;
    directory[base + 64..base + 66].copy_from_slice(&name_bytes.to_le_bytes());
    directory[base + 66] = kind;
    set_u32(directory, base + 68, FREE);
    set_u32(directory, base + 72, FREE);
    set_u32(directory, base + 76, FREE);
    set_u32(directory, base + 116, start);
    set_u32(directory, base + 120, size);
}

fn compound_with_entries(entries: usize) -> Vec<u8> {
    let directory_sectors = entries.div_ceil(SECTOR / ENTRY);
    let mut fat_sectors = 1;
    while (fat_sectors + directory_sectors + WORKBOOK_SECTORS).div_ceil(SECTOR / 4) > fat_sectors {
        fat_sectors += 1;
    }
    let directory_start = fat_sectors;
    let workbook_start = directory_start + directory_sectors;
    let total = workbook_start + WORKBOOK_SECTORS;
    let mut fat = vec![FREE; fat_sectors * SECTOR / 4];
    fat[..fat_sectors].fill(FAT_MARK);
    for (start, end) in [(directory_start, workbook_start), (workbook_start, total)] {
        for (id, slot) in fat.iter_mut().enumerate().take(end).skip(start) {
            *slot = if id + 1 == end { END } else { id as u32 + 1 };
        }
    }
    let mut header = vec![0u8; SECTOR];
    header[..8].copy_from_slice(&[0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1]);
    header[30..32].copy_from_slice(&9u16.to_le_bytes());
    header[32..34].copy_from_slice(&6u16.to_le_bytes());
    set_u32(&mut header, 44, fat_sectors as u32);
    set_u32(&mut header, 48, directory_start as u32);
    set_u32(&mut header, 60, END);
    set_u32(&mut header, 68, END);
    for slot in 0..109 {
        let id = if slot < fat_sectors {
            slot as u32
        } else {
            FREE
        };
        set_u32(&mut header, 76 + slot * 4, id);
    }
    let mut directory = vec![0u8; directory_sectors * SECTOR];
    set_entry(&mut directory, 0, "Root Entry", 5, END, 0);
    set_entry(
        &mut directory,
        1,
        "Workbook",
        2,
        workbook_start as u32,
        (WORKBOOK_SECTORS * SECTOR) as u32,
    );
    for slot in 2..entries {
        set_entry(&mut directory, slot, "Other", 2, FREE, 4096);
    }
    let mut bytes = header;
    for id in fat {
        bytes.extend(id.to_le_bytes());
    }
    bytes.extend(directory);
    bytes.resize(bytes.len() + WORKBOOK_SECTORS * SECTOR, 0);
    bytes
}

fn steps(entries: usize) -> u64 {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.xls");
    std::fs::write(&path, compound_with_entries(entries)).unwrap();
    ENTRY_STEPS.with(|steps| steps.set(0));
    check(&path, 1 << 30).unwrap();
    ENTRY_STEPS.with(|steps| steps.get())
}

#[test]
fn directory_walk_is_linear_in_the_entry_count() {
    let base = steps(BASE_ENTRIES);
    let scaled = steps(BASE_ENTRIES * 8);
    assert!(base > 0);
    assert!(scaled <= 8 * base + 64, "{base} -> {scaled}");
}

#[test]
fn a_looping_chain_on_another_stream_ends_the_walk() {
    let mut bytes = compound_with_entries(3);
    let spare = bytes.len() / SECTOR - 1;
    set_u32(&mut bytes, SECTOR + spare * 4, spare as u32);
    set_u32(&mut bytes, 2 * SECTOR + 2 * ENTRY + 116, spare as u32);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.xls");
    std::fs::write(&path, bytes).unwrap();
    assert!(check(&path, 1 << 30).is_ok());
}
