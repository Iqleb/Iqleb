use crate::xls_sst_surrogate::{directory_entry, plain, text_column as read, workbook};

const NONE: u32 = 0xFFFF_FFFF;
const END: u32 = 0xFFFF_FFFE;
const STREAM: usize = 4096;

fn entry(name: &str, kind: u8, links: [u32; 3], start: u32, size: u32) -> Vec<u8> {
    let mut bytes = directory_entry(name, kind, start, size);
    for (index, link) in links.into_iter().enumerate() {
        bytes[68 + index * 4..72 + index * 4].copy_from_slice(&link.to_le_bytes());
    }
    bytes
}

fn root(child: u32) -> Vec<u8> {
    entry("Root Entry", 5, [NONE, NONE, child], END, 0)
}

fn stream(name: &str, links: [u32; 3], start: u32) -> Vec<u8> {
    entry(name, 2, links, start, STREAM as u32)
}

fn storage(child: u32) -> Vec<u8> {
    entry("MBD00000001", 1, [NONE, NONE, child], 0, 0)
}

fn padded(text: &str) -> Vec<u8> {
    let codepage = if text == "REAL" { 437 } else { 1200 };
    let mut bytes = workbook(&[plain("text"), plain(text)], 8224, Some(codepage));
    bytes.resize(STREAM, 0);
    bytes
}

fn compound(first: &str, second: &str, directory: &[Vec<u8>]) -> Vec<u8> {
    let mut directory = directory.concat();
    let sectors = directory.len().div_ceil(512);
    directory.resize(sectors * 512, 0);
    let fat_sector = 16 + sectors as u32;
    let mut header = vec![0xFFu8; 512];
    header[..44].fill(0);
    header[..8].copy_from_slice(&[0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1]);
    for (at, value) in [(24, 0x3Eu16), (26, 3), (28, 0xFFFE), (30, 9), (32, 6)] {
        header[at..at + 2].copy_from_slice(&value.to_le_bytes());
    }
    let fields = [
        (44, 1),
        (48, 16),
        (52, 0),
        (56, 4096),
        (60, END),
        (64, 0),
        (68, END),
        (72, 0),
        (76, fat_sector),
    ];
    for (at, value) in fields {
        header[at..at + 4].copy_from_slice(&u32::to_le_bytes(value));
    }
    let mut fat = vec![NONE; 128];
    for sector in (0..15).chain(16..fat_sector as usize - 1) {
        fat[sector] = sector as u32 + 1;
    }
    for sector in [7, 15, fat_sector as usize - 1] {
        fat[sector] = END;
    }
    fat[fat_sector as usize] = 0xFFFF_FFFD;
    let fat: Vec<u8> = fat.into_iter().flat_map(u32::to_le_bytes).collect();
    [header, padded(first), padded(second), directory, fat].concat()
}

fn embedded_first() -> Vec<u8> {
    compound(
        "EMBEDDED",
        "REAL",
        &[
            root(2),
            stream("Workbook", [NONE, NONE, NONE], 0),
            stream("Workbook", [NONE, 3, NONE], 8),
            storage(1),
        ],
    )
}

fn real_first() -> Vec<u8> {
    compound(
        "REAL",
        "EMBEDDED",
        &[
            root(1),
            stream("Workbook", [NONE, 3, NONE], 0),
            stream("Workbook", [NONE, NONE, NONE], 8),
            storage(2),
        ],
    )
}

fn chained_siblings() -> Vec<u8> {
    compound(
        "EMBEDDED",
        "REAL",
        &[
            root(2),
            stream("Workbook", [NONE, NONE, NONE], 0),
            stream("Workbook", [NONE, 3, NONE], 8),
            storage(4),
            stream("Other", [5, NONE, NONE], 0),
            stream("Pad", [NONE, 1, NONE], 0),
        ],
    )
}

fn damaged(entries: Vec<Vec<u8>>) -> Vec<u8> {
    compound("REAL", "UNUSED", &entries)
}

fn only_nested() -> Vec<u8> {
    compound(
        "EMBEDDED",
        "OTHER",
        &[
            root(3),
            stream("Workbook", [NONE, NONE, NONE], 0),
            stream("Other", [NONE, NONE, NONE], 8),
            storage(1),
        ],
    )
}

fn nested_book_beside_root_workbook() -> Vec<u8> {
    compound(
        "EMBEDDED",
        "REAL",
        &[
            root(2),
            stream("Book", [NONE, NONE, NONE], 0),
            stream("Workbook", [NONE, 3, NONE], 8),
            storage(1),
        ],
    )
}

#[test]
fn the_root_workbook_stream_is_read_whatever_the_order_of_the_directory() {
    assert_eq!(read(&embedded_first()).unwrap(), ["REAL"]);
    assert_eq!(read(&real_first()).unwrap(), ["REAL"]);
}

#[test]
fn nested_streams_reached_through_sibling_links_are_never_read() {
    assert_eq!(read(&chained_siblings()).unwrap(), ["REAL"]);
}

#[test]
fn a_nested_book_stream_never_stands_in_for_the_root_workbook_stream() {
    assert_eq!(read(&nested_book_beside_root_workbook()).unwrap(), ["REAL"]);
}

#[test]
fn a_workbook_stream_only_inside_a_sub_storage_is_not_read() {
    let error = read(&only_nested()).unwrap_err();
    assert!(!error.contains("EMBEDDED"), "{error}");
}

#[test]
fn a_storage_linked_back_to_the_root_leaves_the_root_workbook_readable() {
    let root = entry("Root Entry", 5, [1, NONE, 1], END, 0);
    let book = stream("Workbook", [NONE, NONE, NONE], 0);
    assert_eq!(
        read(&damaged(vec![root, book, storage(0)])).unwrap(),
        ["REAL"]
    );
}

#[test]
fn a_storage_that_is_its_own_child_leaves_the_root_workbook_readable() {
    let book = stream("Workbook", [NONE, NONE, NONE], 0);
    assert_eq!(
        read(&damaged(vec![root(1), book, storage(2)])).unwrap(),
        ["REAL"]
    );
}

#[test]
fn a_loop_of_sibling_links_inside_a_storage_leaves_the_root_workbook_readable() {
    let directory = vec![
        root(1),
        stream("Workbook", [NONE, NONE, NONE], 0),
        storage(3),
        stream("Other", [NONE, 4, NONE], 8),
        stream("Pad", [NONE, 3, NONE], 8),
    ];
    assert_eq!(read(&damaged(directory)).unwrap(), ["REAL"]);
}
