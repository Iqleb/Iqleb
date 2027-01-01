use crate::common::options::options_for;
use std::path::{Path, PathBuf};

use iqleb_core::{convert, inspect, OutputFormat};

use crate::avro_declared_counts::in_child_with_budget;
use crate::xls_short_records::{formula, string_record, workbook, BIFF8, TEXT_RESULT};
use crate::xls_sst_surrogate::directory_entry;

const BUDGET_MIB: u64 = 128;
const RECORDS: usize = 20_000;

struct Seeded(u64);

impl Seeded {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
}

const SECTOR: usize = 4096;
const FAT_ENTRIES: usize = SECTOR / 4;
const FREE: u32 = 0xFFFF_FFFF;
const END: u32 = 0xFFFF_FFFE;
const FAT_SECTOR: u32 = 0xFFFF_FFFD;

fn container(stream: &[u8]) -> Vec<u8> {
    let mut body = stream.to_vec();
    body.resize(body.len().max(SECTOR).next_multiple_of(SECTOR), 0);
    let data = body.len() / SECTOR;
    let fats = (data + 2).div_ceil(FAT_ENTRIES - 1);
    let mut header = vec![0u8; SECTOR];
    header[..8].copy_from_slice(&[0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1]);
    header[24..26].copy_from_slice(&0x3Eu16.to_le_bytes());
    header[26..28].copy_from_slice(&4u16.to_le_bytes());
    header[28..30].copy_from_slice(&0xFFFEu16.to_le_bytes());
    header[30..32].copy_from_slice(&12u16.to_le_bytes());
    header[32..34].copy_from_slice(&6u16.to_le_bytes());
    header[40..44].copy_from_slice(&1u32.to_le_bytes());
    header[44..48].copy_from_slice(&(fats as u32).to_le_bytes());
    header[48..52].copy_from_slice(&((data + fats) as u32).to_le_bytes());
    header[56..60].copy_from_slice(&4096u32.to_le_bytes());
    header[60..64].copy_from_slice(&END.to_le_bytes());
    header[68..72].copy_from_slice(&END.to_le_bytes());
    header[76..SECTOR].fill(0xFF);
    for index in 0..fats {
        let at = 76 + 4 * index;
        header[at..at + 4].copy_from_slice(&((data + index) as u32).to_le_bytes());
    }
    let mut fat = vec![FREE; fats * FAT_ENTRIES];
    for (sector, entry) in fat.iter_mut().take(data).enumerate() {
        *entry = if sector + 1 == data {
            END
        } else {
            sector as u32 + 1
        };
    }
    fat[data..data + fats].fill(FAT_SECTOR);
    fat[data + fats] = END;
    let mut directory = directory_entry("Root Entry", 5, 0, 0);
    directory.extend(directory_entry(
        "Workbook",
        2,
        0,
        stream.len().max(SECTOR) as u32,
    ));
    directory.resize(SECTOR, 0);
    let fat: Vec<u8> = fat.iter().flat_map(|entry| entry.to_le_bytes()).collect();
    [header, body, fat, directory].concat()
}

fn repair_book(dir: &Path, seed: u64, records: usize) -> PathBuf {
    let mut seed = Seeded(seed);
    let mut cells = Vec::new();
    for _ in 0..records {
        let row = (seed.next() % 1_000) as u16 + 1;
        cells.push(formula(0x0006, row, TEXT_RESULT, 20));
        cells.push(string_record(BIFF8, "x"));
    }
    let stream = workbook(BIFF8, &[], &cells);
    let path = dir.join(format!("repair{records}.xls"));
    std::fs::write(&path, container(&stream)).unwrap();
    path
}

fn to_csv(book: &Path) -> Result<(), iqleb_core::IqlebError> {
    let options = options_for(OutputFormat::Csv);
    convert(book, &book.with_extension("csv"), &options, |_| {}).map(drop)
}

#[test]
fn seeded_repair_family_is_charged_at_n_and_refused_at_eight_n() {
    if !in_child_with_budget(BUDGET_MIB) {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    to_csv(&repair_book(dir.path(), 11, RECORDS)).unwrap();
    let book = repair_book(dir.path(), 11, RECORDS * 8);
    let error = to_csv(&book).unwrap_err();
    assert_eq!(error.kind(), "needs-memory", "{error}");
    assert_eq!(
        inspect(&book, None).unwrap_err().to_string(),
        error.to_string()
    );
}

const ENTRY: usize = 128;
const SIZE_UPPER_HALF: usize = 124;
const SMALL: usize = 50;
const OVERSIZED: &str = "more than an .xls stream can hold";

fn sized_book(dir: &Path, seed: u64, slot: usize, upper: u32) -> PathBuf {
    let book = repair_book(dir, seed, SMALL);
    let mut bytes = std::fs::read(&book).unwrap();
    let at = bytes.len() - SECTOR + slot * ENTRY + SIZE_UPPER_HALF;
    bytes[at..at + 4].copy_from_slice(&upper.to_le_bytes());
    let path = dir.join(format!("sized{slot}-{upper}.xls"));
    std::fs::write(&path, bytes).unwrap();
    path
}

#[test]
fn seeded_entry_size_family_converts_inside_the_stream_range_and_is_refused_beyond_it() {
    let dir = tempfile::tempdir().unwrap();
    let mut seed = Seeded(23);
    for slot in 0..3 {
        to_csv(&sized_book(dir.path(), 23, slot, 0)).unwrap();
        let upper = (seed.next() as u32).max(1);
        let book = sized_book(dir.path(), 23, slot, upper);
        let error = to_csv(&book).unwrap_err();
        assert_eq!(error.kind(), "invalid-data", "{error}");
        assert!(error.to_string().contains(OVERSIZED), "{error}");
        assert_eq!(
            inspect(&book, None).unwrap_err().to_string(),
            error.to_string()
        );
    }
}
