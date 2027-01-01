#![cfg(target_os = "linux")]

use crate::common::options::options_for;
use std::path::Path;

use iqleb_core::{convert, OutputFormat};

use crate::excel_legacy_allocation::{
    set_u32, valid_workbook, write, Container, END_OF_CHAIN, SECTOR,
};

const DIRECTORY_SECTOR: usize = 1;
const FAT_SECTOR: usize = 0;
const OTHER_STREAM_SLOT: usize = 2;
const ENTRY: usize = 128;
const SHARING: &str =
    "its workbook stream shares a sector with the FAT, the directory or another stream";

fn refusal(file: &Container) -> Option<String> {
    let dir = tempfile::tempdir().unwrap();
    let input = write(dir.path(), "book.xls", &file.bytes());
    outcome(&input, &dir.path().join("book.csv"))
}

fn outcome(input: &Path, output: &Path) -> Option<String> {
    convert(input, output, &options_for(OutputFormat::Csv), |_| {})
        .err()
        .map(|error| error.to_string())
}

fn other_stream(file: &mut Container, start: u32) {
    let base = OTHER_STREAM_SLOT * ENTRY;
    for (index, unit) in "Other".encode_utf16().enumerate() {
        file.directory[base + index * 2..base + index * 2 + 2].copy_from_slice(&unit.to_le_bytes());
    }
    file.directory[base + 64..base + 66].copy_from_slice(&12u16.to_le_bytes());
    file.directory[base + 66] = 2;
    set_u32(&mut file.directory, base + 116, start);
    set_u32(&mut file.directory, base + 120, 4096);
}

#[test]
fn a_workbook_chain_that_runs_through_the_directory_is_refused() {
    let mut file = valid_workbook();
    file.fat[4] = DIRECTORY_SECTOR as u32;
    file.fat[DIRECTORY_SECTOR] = 6;
    let message = refusal(&file).expect("the shared sector must be refused");
    assert!(message.contains(SHARING), "{message}");
}

#[test]
fn a_workbook_chain_that_runs_through_the_fat_is_refused() {
    let mut file = valid_workbook();
    file.fat[4] = FAT_SECTOR as u32;
    file.fat[FAT_SECTOR] = 6;
    let message = refusal(&file).expect("the shared sector must be refused");
    assert!(message.contains(SHARING), "{message}");
}

#[test]
fn a_workbook_sector_that_the_header_also_lists_as_a_fat_sector_is_refused() {
    let mut file = valid_workbook();
    set_u32(&mut file.header, 44, 2);
    set_u32(&mut file.header, 80, 5);
    let message = refusal(&file).expect("the shared sector must be refused");
    assert!(message.contains(SHARING), "{message}");
}

#[test]
fn a_second_stream_over_the_workbook_sectors_is_refused() {
    let mut file = valid_workbook();
    other_stream(&mut file, 5);
    let message = refusal(&file).expect("the shared sector must be refused");
    assert!(message.contains(SHARING), "{message}");
}

#[test]
fn a_second_stream_in_sectors_of_its_own_is_accepted() {
    let mut file = valid_workbook();
    let own = file.stream.len() / SECTOR + 2;
    file.fat[own] = END_OF_CHAIN;
    file.stream.extend(vec![0; SECTOR]);
    other_stream(&mut file, own as u32);
    assert_eq!(refusal(&file), None);
}

#[test]
fn a_workbook_in_sectors_of_its_own_is_accepted() {
    assert_eq!(refusal(&valid_workbook()), None);
}
