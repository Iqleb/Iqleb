use crate::common::options::options_for;
use iqleb_core::{convert, OutputFormat};

use crate::excel_legacy_container::{set_u32, valid_workbook, write, Container, END_OF_CHAIN};

const MINI_FAT_START: usize = 60;
const MINI_FAT_SECTORS: usize = 64;
const ROOT_ENTRY_START: usize = 116;
const ROOT_ENTRY_SIZE: usize = 120;
const OTHER_STREAM_SLOT: usize = 2;
const ENTRY: usize = 128;
const STREAM_SECTOR: u32 = 2;
const DIRECTORY_SECTOR: usize = 1;
const SHARING: &str =
    "its workbook stream shares a sector with the FAT, the directory or another stream";
const DAMAGED: &str = "expected XLS: its mini stream chain cannot be followed";

fn outcome(bytes: &[u8]) -> Result<u64, String> {
    let dir = tempfile::tempdir().unwrap();
    let input = write(dir.path(), "book.xls", bytes);
    let options = options_for(OutputFormat::Csv);
    convert(&input, &dir.path().join("book.csv"), &options, |_| {})
        .map(|summary| summary.rows)
        .map_err(|error| error.to_string())
}

fn declare_mini_fat(file: &mut Container, start: u32, sectors: u32) {
    set_u32(&mut file.header, MINI_FAT_START, start);
    set_u32(&mut file.header, MINI_FAT_SECTORS, sectors);
}

fn add_stream(file: &mut Container, size: u32) {
    let base = OTHER_STREAM_SLOT * ENTRY;
    for (index, unit) in "Other".encode_utf16().enumerate() {
        file.directory[base + index * 2..base + index * 2 + 2].copy_from_slice(&unit.to_le_bytes());
    }
    file.directory[base + 64..base + 66].copy_from_slice(&12u16.to_le_bytes());
    file.directory[base + 66] = 2;
    set_u32(&mut file.directory, base + ROOT_ENTRY_START, 0);
    set_u32(&mut file.directory, base + ROOT_ENTRY_SIZE, size);
}

fn refused_by_mini_stream(bytes: &[u8]) {
    let message = outcome(bytes).expect_err("the mini stream chain is broken");
    assert!(message.contains(DAMAGED), "{message}");
}

#[test]
fn a_mini_fat_count_no_stream_uses_does_not_refuse_the_file() {
    let mut file = valid_workbook();
    declare_mini_fat(&mut file, 0, 1);
    assert_eq!(outcome(&file.bytes()), Ok(1));
}

#[test]
fn a_stale_mini_fat_start_inside_the_workbook_does_not_refuse_the_file() {
    let mut file = valid_workbook();
    declare_mini_fat(&mut file, STREAM_SECTOR, 1);
    assert_eq!(outcome(&file.bytes()), Ok(1));
}

#[test]
fn a_stale_mini_fat_start_past_the_end_does_not_refuse_the_file() {
    let mut file = valid_workbook();
    declare_mini_fat(&mut file, 5000, 1);
    assert_eq!(outcome(&file.bytes()), Ok(1));
}

#[test]
fn a_stale_root_start_with_a_zero_size_does_not_refuse_the_file() {
    let mut file = valid_workbook();
    declare_mini_fat(&mut file, 0, 1);
    set_u32(&mut file.directory, ROOT_ENTRY_START, STREAM_SECTOR);
    assert_eq!(outcome(&file.bytes()), Ok(1));
}

#[test]
fn a_mini_fat_count_larger_than_the_file_is_refused_even_when_unused() {
    let mut file = valid_workbook();
    declare_mini_fat(&mut file, 0, 100_000);
    let message = outcome(&file.bytes()).expect_err("the count lies");
    assert!(message.contains("mini FAT sectors"), "{message}");
}

#[test]
fn a_small_stream_with_a_mini_fat_start_past_the_end_is_refused() {
    let mut file = valid_workbook();
    declare_mini_fat(&mut file, 5000, 1);
    add_stream(&mut file, 100);
    refused_by_mini_stream(&file.bytes());
}

#[test]
fn a_small_stream_with_a_mini_fat_chain_that_loops_is_refused() {
    let mut file = valid_workbook();
    let looping = file.fat.len() as u32 - 1;
    file.fat[looping as usize] = looping;
    declare_mini_fat(&mut file, looping, 2);
    add_stream(&mut file, 100);
    let mut bytes = file.bytes();
    bytes.extend(vec![0u8; 512 * 4]);
    refused_by_mini_stream(&bytes);
}

#[test]
fn a_small_stream_with_a_mini_fat_chain_cut_off_by_the_file_end_is_refused() {
    let mut file = valid_workbook();
    let last = (STREAM_SECTOR as usize + file.stream.len() / 512 - 1) as u32;
    file.fat[last as usize] = END_OF_CHAIN;
    declare_mini_fat(&mut file, last, 1);
    add_stream(&mut file, 100);
    let bytes = file.bytes();
    refused_by_mini_stream(&bytes[..bytes.len() - 100]);
}

#[test]
fn a_root_entry_claiming_a_mini_stream_with_a_broken_chain_is_refused() {
    let mut file = valid_workbook();
    declare_mini_fat(&mut file, 0, 1);
    set_u32(&mut file.directory, ROOT_ENTRY_START, 5000);
    set_u32(&mut file.directory, ROOT_ENTRY_SIZE, 512);
    refused_by_mini_stream(&file.bytes());
}

#[test]
fn a_root_entry_claiming_a_mini_stream_larger_than_the_file_is_refused() {
    let mut file = valid_workbook();
    declare_mini_fat(&mut file, 0, 1);
    set_u32(&mut file.directory, ROOT_ENTRY_SIZE, u32::MAX);
    let message = outcome(&file.bytes()).expect_err("the size lies");
    assert!(message.contains("mini stream is"), "{message}");
}

#[test]
fn a_small_stream_with_a_zero_mini_fat_count_leaves_the_start_unchecked() {
    let mut file = valid_workbook();
    declare_mini_fat(&mut file, 5000, 0);
    add_stream(&mut file, 100);
    assert_eq!(outcome(&file.bytes()), Ok(1));
}

#[test]
fn a_mini_fat_a_small_stream_needs_that_runs_through_the_workbook_is_refused() {
    let mut file = valid_workbook();
    let sectors = (file.stream.len() / 512) as u32;
    declare_mini_fat(&mut file, STREAM_SECTOR, sectors);
    add_stream(&mut file, 100);
    let message = outcome(&file.bytes()).expect_err("the sector is shared");
    assert!(message.contains(SHARING), "{message}");
}

#[test]
fn a_mini_stream_container_that_runs_through_the_workbook_is_refused() {
    let mut file = valid_workbook();
    declare_mini_fat(&mut file, 0, 1);
    let size = file.stream.len() as u32;
    set_u32(&mut file.directory, ROOT_ENTRY_START, STREAM_SECTOR);
    set_u32(&mut file.directory, ROOT_ENTRY_SIZE, size);
    let message = outcome(&file.bytes()).expect_err("the sector is shared");
    assert!(message.contains(SHARING), "{message}");
}

fn mini_fat_over_the_workbook_with_a_stream_of(size: u32) -> Vec<u8> {
    let mut file = valid_workbook();
    declare_mini_fat(&mut file, STREAM_SECTOR, 1);
    add_stream(&mut file, size);
    file.bytes()
}

#[test]
fn a_stream_of_one_to_4095_bytes_needs_the_mini_stream() {
    for size in [1, 2, 4095] {
        refused_by_mini_stream(&mini_fat_over_the_workbook_with_a_stream_of(size));
    }
}

#[test]
fn a_stream_of_zero_or_at_least_4096_bytes_does_not_need_the_mini_stream() {
    for size in [0, 4096, 4097] {
        assert_eq!(
            outcome(&mini_fat_over_the_workbook_with_a_stream_of(size)),
            Ok(1),
            "{size}"
        );
    }
}

#[test]
fn a_root_entry_of_one_byte_needs_the_mini_stream() {
    let mut file = valid_workbook();
    declare_mini_fat(&mut file, 0, 1);
    set_u32(&mut file.directory, ROOT_ENTRY_START, 5000);
    set_u32(&mut file.directory, ROOT_ENTRY_SIZE, 1);
    refused_by_mini_stream(&file.bytes());
}

#[test]
fn a_root_entry_of_zero_bytes_with_a_broken_start_does_not_refuse_the_file() {
    let mut file = valid_workbook();
    declare_mini_fat(&mut file, 0, 1);
    set_u32(&mut file.directory, ROOT_ENTRY_START, 5000);
    assert_eq!(outcome(&file.bytes()), Ok(1));
}

#[test]
fn a_directory_chain_that_runs_into_the_workbook_is_refused() {
    let mut file = valid_workbook();
    file.fat[DIRECTORY_SECTOR] = STREAM_SECTOR;
    let message = outcome(&file.bytes()).expect_err("the sector is shared");
    assert!(message.contains(SHARING), "{message}");
}

#[test]
fn a_small_stream_with_a_zero_mini_fat_count_ignores_a_start_with_a_high_byte() {
    for start in [0x0100_0000, 0x7F00_0000, 0xFF00_0000] {
        let mut file = valid_workbook();
        declare_mini_fat(&mut file, start, 0);
        add_stream(&mut file, 100);
        assert_eq!(outcome(&file.bytes()), Ok(1), "{start:#x}");
    }
}

#[test]
fn a_workbook_stored_in_the_mini_stream_still_converts() {
    let fixture =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/xls/truncatable.xls");
    assert_eq!(outcome(&std::fs::read(fixture).unwrap()), Ok(30));
}
