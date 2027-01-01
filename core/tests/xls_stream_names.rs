use crate::xls_sst_surrogate::{biff5_workbook, directory_entry, plain, text_column, workbook};

const SECTOR: usize = 512;
const LARGE_SECTOR: usize = 4096;
const STREAM_FLOOR: usize = 4096;
const OLD_BOOK: &[u8] = b"old book text";
const CURRENT_TEXT: &str = "ri \u{25a0} s g \u{2022}rM S \u{2019}";

fn sectors_of(stream: &[u8], sector: usize) -> Vec<u8> {
    let mut padded = stream.to_vec();
    padded.resize(padded.len().max(STREAM_FLOOR).next_multiple_of(sector), 0);
    padded
}

pub(crate) fn compound(streams: &[(&str, &[u8])], sector: usize) -> Vec<u8> {
    let bodies: Vec<Vec<u8>> = streams
        .iter()
        .map(|(_, bytes)| sectors_of(bytes, sector))
        .collect();
    let data_sectors: usize = bodies.iter().map(|body| body.len() / sector).sum();
    let large = sector == LARGE_SECTOR;
    let mut header = vec![0u8; sector];
    header[..8].copy_from_slice(&[0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1]);
    header[24..26].copy_from_slice(&0x3Eu16.to_le_bytes());
    header[26..28].copy_from_slice(&(if large { 4u16 } else { 3 }).to_le_bytes());
    header[28..30].copy_from_slice(&0xFFFEu16.to_le_bytes());
    header[30..32].copy_from_slice(&(if large { 12u16 } else { 9 }).to_le_bytes());
    header[32..34].copy_from_slice(&6u16.to_le_bytes());
    header[44..48].copy_from_slice(&1u32.to_le_bytes());
    if large {
        header[40..44].copy_from_slice(&1u32.to_le_bytes());
    }
    header[48..52].copy_from_slice(&((data_sectors + 1) as u32).to_le_bytes());
    header[56..60].copy_from_slice(&4096u32.to_le_bytes());
    header[60..64].copy_from_slice(&0xFFFF_FFFEu32.to_le_bytes());
    header[68..72].copy_from_slice(&0xFFFF_FFFEu32.to_le_bytes());
    header[76..80].copy_from_slice(&(data_sectors as u32).to_le_bytes());
    header[80..SECTOR].fill(0xFF);
    let mut fat = vec![0xFF_u8; sector];
    let mut set = |sector: usize, next: u32| {
        fat[sector * 4..sector * 4 + 4].copy_from_slice(&next.to_le_bytes());
    };
    let mut directory = directory_entry("Root Entry", 5, if large { 0 } else { 0xFFFF_FFFE }, 0);
    let mut first = 0;
    for ((name, bytes), body) in streams.iter().zip(&bodies) {
        let count = body.len() / sector;
        for sector in first..first + count {
            set(
                sector,
                if sector + 1 == first + count {
                    0xFFFF_FFFE
                } else {
                    sector as u32 + 1
                },
            );
        }
        directory.extend(directory_entry(
            name,
            2,
            first as u32,
            bytes.len().max(STREAM_FLOOR) as u32,
        ));
        first += count;
    }
    set(data_sectors, 0xFFFF_FFFD);
    let directory_sectors = directory.len().div_ceil(sector);
    for sector in 0..directory_sectors {
        let next = if sector + 1 == directory_sectors {
            0xFFFF_FFFE
        } else {
            (data_sectors + sector + 2) as u32
        };
        set(data_sectors + 1 + sector, next);
    }
    directory.resize(directory_sectors * sector, 0);
    [header, bodies.concat(), fat, directory].concat()
}

fn current(codepage: Option<u16>) -> Vec<u8> {
    workbook(&[plain("text"), plain(CURRENT_TEXT)], 8224, codepage)
}

fn cells(streams: &[(&str, &[u8])]) -> Vec<String> {
    cells_in(streams, SECTOR)
}

fn cells_in(streams: &[(&str, &[u8])], sector: usize) -> Vec<String> {
    text_column(&compound(streams, sector)).unwrap()
}

fn read(names: [&str; 2], codepage: Option<u16>) -> Vec<String> {
    let current = current(codepage);
    let old = biff5_workbook(1252, &[OLD_BOOK]);
    cells(&[(names[0], &old), (names[1], &current)])
}

#[test]
fn a_differently_cased_workbook_stream_beats_the_older_book_stream() {
    for codepage in [None, Some(1200), Some(1252)] {
        assert_eq!(
            read(["Book", "WorkBook"], codepage),
            [CURRENT_TEXT],
            "{codepage:?}"
        );
    }
}

#[test]
fn every_casing_of_the_workbook_stream_name_is_found() {
    for name in ["WORKBOOK", "workbook", "wOrKbOoK"] {
        assert_eq!(read(["Book", name], None), [CURRENT_TEXT], "{name}");
    }
}

#[test]
fn an_exact_workbook_stream_keeps_priority_over_a_casing_variant() {
    assert_eq!(read(["WorkBook", "Workbook"], None), [CURRENT_TEXT]);
}

#[test]
fn a_lone_differently_cased_book_stream_is_read() {
    let old = biff5_workbook(1252, &[OLD_BOOK]);
    for name in ["BOOK", "book"] {
        assert_eq!(cells(&[(name, &old)]), ["old book text"], "{name}");
    }
}

#[test]
fn the_workbook_stream_is_read_when_the_book_stream_comes_after_it() {
    let current = current(None);
    let old = biff5_workbook(1252, &[OLD_BOOK]);
    assert_eq!(
        cells(&[("WorkBook", &current), ("Book", &old)]),
        [CURRENT_TEXT]
    );
}

#[test]
fn a_workbook_stream_listed_in_a_later_directory_sector_is_found() {
    let current = current(None);
    let old = biff5_workbook(1252, &[OLD_BOOK]);
    let filler = vec![0u8; 16];
    let streams: Vec<(&str, &[u8])> = vec![
        ("Book", &old),
        ("One", &filler),
        ("Two", &filler),
        ("Three", &filler),
        ("Four", &filler),
        ("Five", &filler),
        ("WorkBook", &current),
    ];
    assert_eq!(cells(&streams), [CURRENT_TEXT]);
}

#[test]
fn a_workbook_stream_in_a_compound_file_of_4096_byte_sectors_is_found() {
    let current = current(None);
    let old = biff5_workbook(1252, &[OLD_BOOK]);
    let filler = vec![0u8; 16];
    let streams: Vec<(&str, &[u8])> = vec![
        ("Book", &old),
        ("One", &filler),
        ("Two", &filler),
        ("Three", &filler),
        ("Four", &filler),
        ("WorkBook", &current),
    ];
    assert_eq!(cells_in(&streams, LARGE_SECTOR), [CURRENT_TEXT]);
}
