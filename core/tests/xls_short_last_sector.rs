#![cfg(target_os = "linux")]

use crate::xls_sst_surrogate::converted;
use iqleb_core::OutputFormat;

use crate::excel_legacy_allocation::{
    set_u32, valid_workbook, Container, END_OF_CHAIN, FREE, SECTOR,
};

const CHAIN_REFUSAL: &str = "expected XLS: its workbook stream chain cannot be followed";
const MINI_REFUSAL: &str = "expected XLS: its mini stream chain cannot be followed";
const DIRECTORY_SIZE_AT: usize = 128 + 120;
const PREFIX: usize = 3 * SECTOR;
const STREAM_SECTORS: usize = 9;
const USED_IN_LAST_SECTOR: usize = 300;
const LARGE_USED_END: usize = PREFIX + (STREAM_SECTORS - 1) * SECTOR + USED_IN_LAST_SECTOR;

fn csv_of(bytes: &[u8]) -> Result<String, String> {
    converted(bytes, OutputFormat::Csv)
}

fn zero_padded(bytes: &[u8]) -> Vec<u8> {
    let mut padded = bytes.to_vec();
    padded.resize((bytes.len() - SECTOR).div_ceil(SECTOR) * SECTOR + SECTOR, 0);
    padded
}

fn large_workbook() -> Container {
    let mut file = valid_workbook();
    file.stream.resize(STREAM_SECTORS * SECTOR, 0);
    let last = 2 + STREAM_SECTORS - 1;
    file.fat[last - 1] = last as u32;
    file.fat[last] = END_OF_CHAIN;
    set_u32(
        &mut file.directory,
        DIRECTORY_SIZE_AT,
        ((STREAM_SECTORS - 1) * SECTOR + USED_IN_LAST_SECTOR) as u32,
    );
    file
}

fn mini_workbook(container_first: bool) -> (Vec<u8>, usize) {
    let source = valid_workbook();
    let end = source.stream.iter().rposition(|byte| *byte != 0).unwrap() + 4;
    let mini_sectors = end.div_ceil(64);
    let mut stream = source.stream[..end].to_vec();
    stream.resize(mini_sectors * 64, 0);
    let (container_id, mini_fat_id) = if container_first { (2, 3) } else { (3, 2) };
    let mut fat = vec![FREE; SECTOR / 4];
    fat[..4].copy_from_slice(&[0xFFFF_FFFD, END_OF_CHAIN, END_OF_CHAIN, END_OF_CHAIN]);
    let mut mini_fat = vec![FREE; SECTOR / 4];
    for (index, slot) in mini_fat.iter_mut().enumerate().take(mini_sectors) {
        *slot = if index + 1 == mini_sectors {
            END_OF_CHAIN
        } else {
            index as u32 + 1
        };
    }
    let mut header = source.header;
    set_u32(&mut header, 60, mini_fat_id);
    set_u32(&mut header, 64, 1);
    let mut directory = source.directory;
    set_u32(&mut directory, 116, container_id);
    set_u32(&mut directory, 120, stream.len() as u32);
    set_u32(&mut directory, 128 + 116, 0);
    set_u32(&mut directory, DIRECTORY_SIZE_AT, end as u32);
    let mut bytes = header;
    for id in &fat {
        bytes.extend(id.to_le_bytes());
    }
    bytes.extend(&directory);
    let mini_fat_bytes: Vec<u8> = mini_fat.iter().flat_map(|id| id.to_le_bytes()).collect();
    let mut container = stream;
    container.resize(SECTOR, 0);
    if container_first {
        bytes.extend(&container);
        bytes.extend(&mini_fat_bytes);
        let used = bytes.len();
        return (bytes, used);
    }
    bytes.extend(&mini_fat_bytes);
    bytes.extend(&container);
    let used = PREFIX + SECTOR + mini_sectors * 64;
    (bytes, used)
}

#[test]
fn a_short_last_sector_converts_like_its_zero_padded_copy() {
    let short = large_workbook().bytes()[..LARGE_USED_END].to_vec();
    assert_ne!((short.len() - SECTOR) % SECTOR, 0);
    let padded = csv_of(&zero_padded(&short));
    let converted = csv_of(&short);
    assert!(padded.is_ok(), "{padded:?}");
    assert_eq!(converted, padded);
}

#[test]
fn a_short_last_sector_of_the_mini_stream_container_converts() {
    let (full, used) = mini_workbook(false);
    assert_ne!(used % SECTOR, 0);
    let padded = csv_of(&full);
    assert!(padded.is_ok(), "{padded:?}");
    let converted = csv_of(&full[..used]);
    assert_eq!(converted, padded);
}

#[test]
fn a_sector_that_starts_past_the_end_of_the_file_is_refused() {
    let full = large_workbook().bytes();
    for cut in [
        PREFIX + (STREAM_SECTORS - 1) * SECTOR,
        PREFIX + (STREAM_SECTORS - 2) * SECTOR,
    ] {
        let error = csv_of(&full[..cut]).unwrap_err();
        assert!(error.contains(CHAIN_REFUSAL), "{error}");
    }
}

#[test]
fn a_stream_size_that_needs_bytes_past_the_end_is_refused() {
    let full = large_workbook().bytes();
    let cut = PREFIX + (STREAM_SECTORS - 1) * SECTOR + USED_IN_LAST_SECTOR - 1;
    let error = csv_of(&full[..cut]).unwrap_err();
    assert!(error.contains(CHAIN_REFUSAL), "{error}");
}

#[test]
fn a_short_sector_in_the_middle_of_a_chain_is_refused() {
    let mut file = large_workbook();
    let last = 2 + STREAM_SECTORS - 1;
    file.fat[last - 2] = last as u32;
    file.fat[last] = (last - 1) as u32;
    file.fat[last - 1] = END_OF_CHAIN;
    let full = file.bytes();
    let cut = PREFIX + (STREAM_SECTORS - 1) * SECTOR + USED_IN_LAST_SECTOR;
    let error = csv_of(&full[..cut]).unwrap_err();
    assert!(error.contains(CHAIN_REFUSAL), "{error}");
}

#[test]
fn a_mini_stream_container_cut_short_is_refused() {
    let (full, used) = mini_workbook(false);
    let error = csv_of(&full[..used - 1]).unwrap_err();
    assert!(error.contains(MINI_REFUSAL), "{error}");
}

#[test]
fn a_mini_fat_sector_cut_short_is_refused() {
    let (full, _) = mini_workbook(true);
    let cut = full.len() - SECTOR + 100;
    let error = csv_of(&full[..cut]).unwrap_err();
    assert!(error.contains(MINI_REFUSAL), "{error}");
}

#[test]
fn a_stream_size_one_byte_past_the_length_of_the_file_is_refused_as_larger_than_the_file() {
    let mut file = large_workbook();
    let length = file.bytes().len();
    set_u32(&mut file.directory, DIRECTORY_SIZE_AT, length as u32 + 1);
    let error = csv_of(&file.bytes()).unwrap_err();
    assert!(
        error.contains(&format!(
            "its workbook stream is {} bytes, larger than the {length}-byte file",
            length + 1
        )),
        "{error}"
    );
}
